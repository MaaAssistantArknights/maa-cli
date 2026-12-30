//! Version information and the HTTP client.

use std::{sync::LazyLock, time::Duration};

use semver::Version;

pub const CLI_VERSION_STR: &str = env!("MAA_VERSION");

pub static CLI_VERSION: LazyLock<Version> =
    LazyLock::new(|| Version::parse(CLI_VERSION_STR).expect("CLI version string should be valid"));

pub fn docs_url(version: &Version) -> String {
    let tag = if version.pre.starts_with("nightly.") {
        "nightly".to_owned()
    } else {
        format!("v{version}")
    };
    format!("{}/blob/{tag}/docs/en-US", env!("CARGO_PKG_REPOSITORY"))
}

/// Uses system certificates except on Android, where only apps can access them.
pub fn http_client(https_only: bool) -> anyhow::Result<reqwest::Client> {
    let builder = reqwest::Client::builder()
        .user_agent(format!("maa-cli/{CLI_VERSION_STR}"))
        .https_only(https_only)
        .referer(false)
        .connect_timeout(Duration::from_secs(30))
        // A download can take as long as necessary while data arrives.
        .read_timeout(Duration::from_secs(30));
    #[cfg(target_os = "android")]
    let builder = builder.tls_backend_preconfigured(android_tls()?);
    Ok(builder.build()?)
}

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
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn agent_timeouts() -> anyhow::Result<()> {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}/", listener.local_addr()?);
        let start = tokio::time::Instant::now();
        let request = http_client(false)?.get(url).send();
        let result = tokio::time::timeout(Duration::from_secs(31), request).await?;
        assert!(result.is_err_and(|e| e.is_timeout()));
        assert_eq!(start.elapsed(), Duration::from_secs(30));
        Ok(())
    }
}
