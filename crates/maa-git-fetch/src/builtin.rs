//! Fetching without an installed Git.

use std::{num::NonZeroU32, sync::atomic::AtomicBool};

use gix::{
    error::{OptionExt, message},
    progress::Discard,
    remote::{
        Direction,
        fetch::{Shallow, Tags},
    },
};

pub(super) fn fetch(
    repository: &mut gix::Repository,
    url: &str,
    refspec: &str,
    ssh_command: Option<String>,
    interrupt: &AtomicBool,
) -> gix::Result<gix::ObjectId> {
    if let Some(ssh_command) = ssh_command {
        let mut config = repository.config_snapshot_mut();
        config.set_value(&gix::config::tree::Core::SSH_COMMAND, ssh_command)?;
        config.commit()?;
    }
    let remote = repository
        .remote_at(url)?
        .with_fetch_tags(Tags::None)
        .with_refspecs([refspec], Direction::Fetch)?;
    let mut connection = remote.connect(Direction::Fetch)?;
    let url = connection.transport_mut().to_url();
    if let Some(options) = http_options(repository, url.as_ref())? {
        connection.set_transport_options(options);
    }
    let outcome = connection
        .prepare_fetch(Discard, gix::remote::ref_map::Options::default())?
        .with_shallow(Shallow::DepthAtRemote(NonZeroU32::MIN))
        .receive(Discard, interrupt)?;
    outcome
        .ref_map
        .mappings
        .iter()
        .find(|m| m.local.as_ref().is_some_and(|name| name == super::FETCHED))
        .and_then(|m| m.remote.as_id())
        .map(gix::ObjectId::from)
        .ok_or_raise(|| message("The remote did not advertise the requested object ID"))
}

/// Applies the proxy resolved by gix and the Android root certificates to its reqwest client.
fn http_options(
    repository: &gix::Repository,
    url: &gix::bstr::BStr,
) -> gix::Result<Option<Box<dyn std::any::Any>>> {
    use std::sync::{Arc, Mutex};

    use gix::{
        error::{OptionExt, ResultExt, message},
        protocol::transport::client::blocking_io::http,
    };

    let Some(mut options) = repository.transport_options(url, None)? else {
        return Ok(None);
    };
    let http = options
        .downcast_mut::<http::Options>()
        .ok_or_raise(|| message("Invalid HTTP options"))?;
    let proxy = http.proxy.clone();
    let no_proxy = http
        .no_proxy
        .as_deref()
        .and_then(reqwest::NoProxy::from_string);
    http.backend = Some(Arc::new(Mutex::new(http::reqwest::Options {
        configure_client: Some(Box::new(move |builder| {
            #[cfg(target_os = "android")]
            let builder = builder.tls_backend_preconfigured(android_tls().or_error()?);
            Ok(match proxy.as_deref() {
                None => builder,
                Some("") => builder.no_proxy(),
                Some(url) => builder.proxy(
                    reqwest::Proxy::all(url)
                        .or_error()?
                        .no_proxy(no_proxy.clone()),
                ),
            })
        })),
        ..Default::default()
    })));
    Ok(Some(options))
}

/// Creates the Android TLS configuration with bundled public root certificates.
#[cfg(target_os = "android")]
pub fn android_tls() -> Result<rustls::ClientConfig, rustls::Error> {
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    Ok(rustls::ClientConfig::builder_with_provider(
        rustls::crypto::aws_lc_rs::default_provider().into(),
    )
    .with_safe_default_protocol_versions()?
    .with_root_certificates(roots)
    .with_no_client_auth())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{thread, time::Duration};

    use tiny_http::{Method, Response, Server};

    use super::{AtomicBool, fetch};

    #[test]
    fn git_proxy_and_exclusions_apply_to_fetch() {
        let tmp = tempfile::tempdir().unwrap();
        gix::init_bare(tmp.path()).unwrap();
        let server = Server::http("127.0.0.1:0").unwrap();
        let addr = server.server_addr();
        let proxy = format!("http.proxy=http://{addr}");
        let path = "/repo.git/info/refs?service=git-upload-pack";
        // The same listener sees an absolute URL via the proxy and a path for direct requests.
        let check = |config: &[&str], scheme: &str, method: Method, target: &str| {
            let mut repo = gix::open::Options::isolated()
                .config_overrides(config.iter().copied())
                .open(tmp.path())
                .unwrap();
            let url = format!("{scheme}://{addr}/repo.git");
            thread::scope(|scope| {
                let request = scope.spawn(|| {
                    let request = server
                        .recv_timeout(Duration::from_secs(5))
                        .unwrap()
                        .unwrap();
                    assert_eq!(request.method(), &method);
                    assert_eq!(request.url(), target);
                    request.respond(Response::empty(404)).unwrap();
                });
                assert!(
                    fetch(
                        &mut repo,
                        &url,
                        "+HEAD:refs/maa/resource",
                        None,
                        &AtomicBool::new(false)
                    )
                    .is_err()
                );
                request.join().unwrap();
            });
        };
        check(
            &[&proxy],
            "http",
            Method::Get,
            &format!("http://{addr}{path}"),
        );
        check(&[&proxy], "https", Method::Connect, &addr.to_string());
        check(
            &[&proxy, "gitoxide.http.noProxy=127.0.0.1"],
            "http",
            Method::Get,
            path,
        );
        check(&["http.proxy="], "http", Method::Get, path);
    }
}
