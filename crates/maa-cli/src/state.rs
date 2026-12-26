//! Version information and the HTTP client.

use std::{sync::LazyLock, time::Duration};

use semver::Version;
use ureq::{
    Agent, Body, SendBody,
    middleware::{Middleware, MiddlewareNext},
    tls::{RootCerts, TlsConfig},
};

pub const CLI_VERSION_STR: &str = env!("MAA_VERSION");

pub static CLI_VERSION: LazyLock<Version> =
    LazyLock::new(|| Version::parse(CLI_VERSION_STR).expect("CLI version string should be valid"));

/// Rewrite a GitHub release download URL through a proxy.
///
/// Returns `Some(new_url)` if the URL is a GitHub release download
/// (`github.com/*/releases/download/*`), `None` otherwise.
/// Empty proxy is treated as no-op, returning `None`.
pub(crate) fn rewrite_github_url(url: &str, proxy: &str) -> Option<String> {
    let proxy = proxy.trim();
    if proxy.is_empty() {
        return None;
    }
    // Must be a github.com URL with /releases/download/ in the path
    if !url.contains("github.com/") || !url.contains("/releases/download/") {
        return None;
    }
    // Ensure it's the host, not just somewhere in the URL
    let rest = url.strip_prefix("https://github.com/")?;
    if !rest.contains("/releases/download/") {
        return None;
    }
    let proxy = proxy.trim_end_matches('/');
    Some(format!("{proxy}/{url}"))
}

/// Apply the proxy prefix to a URI if it is a GitHub release download URL.
fn rewrite_uri(uri: &ureq::http::Uri, proxy: &str) -> Option<ureq::http::Uri> {
    rewrite_github_url(&uri.to_string(), proxy).and_then(|new_url| new_url.parse().ok())
}

/// Middleware that rewrites GitHub release download URLs through a proxy.
struct GitHubProxyMiddleware(String);

impl Middleware for GitHubProxyMiddleware {
    fn handle(
        &self,
        mut req: ureq::http::Request<SendBody>,
        next: MiddlewareNext,
    ) -> Result<ureq::http::Response<Body>, ureq::Error> {
        if let Some(uri) = rewrite_uri(req.uri(), &self.0) {
            *req.uri_mut() = uri;
        }
        next.handle(req)
    }
}

pub fn http_agent(proxy: Option<String>) -> Agent {
    #[cfg(target_os = "android")]
    let root_certs = RootCerts::WebPki;
    #[cfg(not(target_os = "android"))]
    let root_certs = RootCerts::PlatformVerifier;

    let mut config = Agent::config_builder()
        .tls_config(TlsConfig::builder().root_certs(root_certs).build())
        .timeout_resolve(Some(Duration::from_secs(10)))
        // All addresses of a host share this time, so that enough is left for IPv4 if IPv6 fails.
        .timeout_connect(Some(Duration::from_secs(30)))
        // This does not limit how long a download takes while data arrives.
        .timeout_per_read(Some(Duration::from_secs(30)))
        .user_agent(format!("maa-cli/{CLI_VERSION_STR}"));

    if let Some(proxy) = proxy {
        config = config.middleware(GitHubProxyMiddleware(proxy));
    }

    config.build().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_tls_roots() {
        let agent = http_agent(None);
        let root_certs = agent.config().tls_config().root_certs();
        #[cfg(target_os = "android")]
        assert!(matches!(root_certs, RootCerts::WebPki));
        #[cfg(not(target_os = "android"))]
        assert!(matches!(root_certs, RootCerts::PlatformVerifier));
    }

    #[test]
    fn agent_timeouts() {
        let agent = http_agent(None);
        let config = agent.config();
        assert!(config.timeout_per_read().is_some());
        let timeouts = config.timeouts();
        assert!(timeouts.resolve.is_some() && timeouts.connect.is_some());
        // Large downloads take long.
        let total = [timeouts.global, timeouts.per_call, timeouts.recv_body];
        assert_eq!(total, [None; 3]);
    }

    #[test]
    fn rewrite_github_release_url() {
        let url = "https://github.com/MaaAssistantArknights/MaaAssistantArknights/releases/download/v4.26.1/MAA-v4.26.1-linux-x86_64.tar.gz";
        let result = rewrite_github_url(url, "https://hk.gh-proxy.org");
        assert_eq!(
            result,
            Some("https://hk.gh-proxy.org/https://github.com/MaaAssistantArknights/MaaAssistantArknights/releases/download/v4.26.1/MAA-v4.26.1-linux-x86_64.tar.gz".to_string())
        );
    }

    #[test]
    fn rewrite_with_trailing_slash_proxy() {
        let url = "https://github.com/MaaAssistantArknights/MaaAssistantArknights/releases/download/v4.26.1/MAA-v4.26.1-linux-x86_64.tar.gz";
        let result = rewrite_github_url(url, "https://hk.gh-proxy.org/");
        assert_eq!(
            result,
            Some("https://hk.gh-proxy.org/https://github.com/MaaAssistantArknights/MaaAssistantArknights/releases/download/v4.26.1/MAA-v4.26.1-linux-x86_64.tar.gz".to_string())
        );
    }

    #[test]
    fn non_github_url_unchanged() {
        let url = "https://example.com/file.tar.gz";
        assert_eq!(rewrite_github_url(url, "https://hk.gh-proxy.org"), None);
    }

    #[test]
    fn github_raw_url_unchanged() {
        let url = "https://github.com/MaaAssistantArknights/MaaRelease/raw/main/version.json";
        assert_eq!(rewrite_github_url(url, "https://hk.gh-proxy.org"), None);
    }

    #[test]
    fn empty_proxy_is_noop() {
        let url = "https://github.com/MaaAssistantArknights/MaaAssistantArknights/releases/download/v4.26.1/MAA-v4.26.1-linux-x86_64.tar.gz";
        assert_eq!(rewrite_github_url(url, ""), None);
    }

    #[test]
    fn rewrite_uri_github_release() {
        let uri: ureq::http::Uri = "https://github.com/MaaAssistantArknights/MaaAssistantArknights/releases/download/v4.26.1/MAA-v4.26.1-linux-x86_64.tar.gz"
            .parse()
            .unwrap();
        let result = rewrite_uri(&uri, "https://hk.gh-proxy.org");
        assert_eq!(
            result.map(|u| u.to_string()),
            Some("https://hk.gh-proxy.org/https://github.com/MaaAssistantArknights/MaaAssistantArknights/releases/download/v4.26.1/MAA-v4.26.1-linux-x86_64.tar.gz".to_string())
        );
    }

    #[test]
    fn rewrite_uri_non_github() {
        let uri: ureq::http::Uri = "https://example.com/file.tar.gz".parse().unwrap();
        assert_eq!(rewrite_uri(&uri, "https://hk.gh-proxy.org"), None);
    }

    #[test]
    fn rewrite_uri_invalid_proxy_returns_none() {
        // Proxy that would produce an invalid URL (e.g. empty) yields no rewrite.
        let uri: ureq::http::Uri = "https://github.com/MaaAssistantArknights/MaaAssistantArknights/releases/download/v4.26.1/MAA-v4.26.1-linux-x86_64.tar.gz"
            .parse()
            .unwrap();
        assert_eq!(rewrite_uri(&uri, ""), None);
    }
}
