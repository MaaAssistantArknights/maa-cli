//! Fetching without an installed Git.

use std::{num::NonZeroU32, path::Path, sync::atomic::AtomicBool};

use anyhow::Result;
use gix::{
    progress::Discard,
    remote::{
        Direction,
        fetch::{Shallow, Tags},
    },
};

pub(super) fn fetch(
    url: &str,
    refspec: &str,
    ssh_command: Option<String>,
    cache: &Path,
) -> Result<()> {
    let mut repository = gix::open(cache)?;
    if let Some(ssh_command) = ssh_command {
        let mut config = repository.config_snapshot_mut();
        config.set_value(&gix::config::tree::Core::SSH_COMMAND, ssh_command)?;
        config.commit()?;
    }
    let remote = repository
        .remote_at(url)?
        .with_fetch_tags(Tags::None)
        .with_refspecs([refspec], Direction::Fetch)?;
    let connection = remote.connect(Direction::Fetch)?;
    #[cfg(target_os = "android")]
    let connection = match http_options(&repository, url)? {
        Some(options) => connection.with_transport_options(options),
        None => connection,
    };
    connection
        .prepare_fetch(Discard, Default::default())?
        .with_shallow(Shallow::DepthAtRemote(NonZeroU32::MIN))
        .receive(Discard, &AtomicBool::new(false))?;
    Ok(())
}

/// Creates options that make HTTPS connections use the bundled root certificates.
///
/// The certificates of Android are only accessible from an app. Returns `None` if `url` does not
/// use HTTP.
#[cfg(target_os = "android")]
fn http_options(repository: &gix::Repository, url: &str) -> Result<Option<Box<dyn std::any::Any>>> {
    use std::sync::{Arc, Mutex};

    use anyhow::Context;
    use gix::{error::ResultExt, protocol::transport::client::blocking_io::http};

    let Some(mut options) = repository.transport_options(url, None)? else {
        return Ok(None);
    };
    let http = options
        .downcast_mut::<http::Options>()
        .context("Invalid HTTP options")?;
    http.backend = Some(Arc::new(Mutex::new(http::reqwest::Options {
        configure_client: Some(Box::new(|builder| {
            let roots =
                rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            let tls = rustls::ClientConfig::builder_with_provider(
                rustls::crypto::aws_lc_rs::default_provider().into(),
            )
            .with_safe_default_protocol_versions()
            .or_error()?
            .with_root_certificates(roots)
            .with_no_client_auth();
            Ok(builder.tls_backend_preconfigured(tls))
        })),
        ..Default::default()
    })));
    Ok(Some(options))
}
