use std::{num::NonZeroU32, sync::atomic::AtomicBool};

use anyhow::{Context, Result, ensure};
use gix::{
    Repository,
    bstr::ByteSlice,
    progress::Discard,
    remote::{
        Direction,
        fetch::{Shallow, Tags},
    },
};

use super::{Git, refspec, ssh_command};

pub(super) fn fetch(
    mut repository: Repository,
    remote: &Git,
    branch: Option<&str>,
    shallow: bool,
) -> Result<String> {
    if let Some(ssh) = ssh_command(remote)? {
        let mut config = repository.config_snapshot_mut();
        config.set_value(&gix::config::tree::Core::SSH_COMMAND, ssh)?;
        config.commit()?;
    }
    let origin = repository
        .remote_at(remote.url.as_str())?
        .with_fetch_tags(Tags::None)
        .with_refspecs([refspec(branch).as_str()], Direction::Fetch)?;
    let connection = origin.connect(Direction::Fetch)?;
    #[cfg(target_os = "android")]
    let connection = {
        use std::sync::{Arc, Mutex};

        use gix::{error::ResultExt, protocol::transport::client::blocking_io::http};
        let url = origin
            .url(Direction::Fetch)
            .context("Missing URL")?
            .to_bstring();
        if let Some(mut options) = repository.transport_options(url.as_bstr(), None)? {
            let http = options
                .downcast_mut::<http::Options>()
                .context("Invalid HTTP options")?;
            http.backend = Some(Arc::new(Mutex::new(http::reqwest::Options {
                configure_client: Some(Box::new(|builder| {
                    let roots = rustls::RootCertStore::from_iter(
                        webpki_roots::TLS_SERVER_ROOTS.iter().cloned(),
                    );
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
            connection.with_transport_options(options)
        } else {
            connection
        }
    };
    let mut fetch = connection.prepare_fetch(Discard, Default::default())?;
    if shallow {
        fetch = fetch.with_shallow(Shallow::DepthAtRemote(NonZeroU32::MIN));
    }
    let result = fetch.receive(Discard, &AtomicBool::new(false))?;
    let [mapping] = result.ref_map.mappings.as_slice() else {
        anyhow::bail!("Expected a single resource branch");
    };
    let id = mapping.remote.as_id().context("Unborn resource branch")?;
    ensure!(
        repository
            .find_reference(super::FETCHED)?
            .try_id()
            .is_some_and(|actual| actual.as_ref() == id),
        "Resource fetch did not update the local reference"
    );
    match branch {
        Some(name) => Ok(name.to_owned()),
        None => Ok(mapping
            .remote
            .as_target()
            .context("Missing symbolic HEAD")?
            .to_str()?
            .strip_prefix("refs/heads/")
            .context("Missing default branch")?
            .to_owned()),
    }
}
