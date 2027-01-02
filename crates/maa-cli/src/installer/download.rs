//! Progress bars and GitHub URLs shared by the downloads.

use anyhow::Result;
use indicatif::{ProgressBar, ProgressStyle};

use crate::context::AppContext;

pub(super) fn progress(name: &str) -> ProgressBar {
    ProgressBar::no_length()
        .with_message(name.to_owned())
        .with_style(
            ProgressStyle::with_template(
                "{msg} [{elapsed_precise}] [{bar:40}] {percent}% {bytes}/{total_bytes} ETA {eta}",
            )
            .expect("valid static progress template")
            .progress_chars("=> "),
        )
}

/// Applies the configured proxy to the URL of a GitHub release file.
pub(super) fn proxied_url(cx: &AppContext, url: &str) -> Result<String> {
    Ok(cx
        .config()?
        .github_proxy()
        .and_then(|proxy| rewrite_github_url(url, proxy))
        .unwrap_or_else(|| url.to_owned()))
}

/// Prefixes a GitHub release download URL with the proxy, returning `None` for other URLs or an
/// invalid proxy. The proxy prefix must omit trailing slashes.
fn rewrite_github_url(url: &str, proxy: &str) -> Option<String> {
    let rest = url.strip_prefix("https://github.com/")?;
    if !rest.contains("/releases/download/") {
        return None;
    }
    let url = format!("{proxy}/{url}");
    reqwest::Url::parse(&url).ok()?;
    Some(url)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn only_github_release_files_use_a_valid_proxy() {
        const PROXY: &str = "https://hk.gh-proxy.org";
        const RELEASE: &str = "https://github.com/a/b/releases/download/v1/file";
        assert_eq!(
            rewrite_github_url(RELEASE, PROXY).unwrap(),
            format!("{PROXY}/{RELEASE}")
        );
        for (url, proxy) in [
            ("https://example.com/releases/download/v1/file", PROXY),
            ("https://github.com/a/b/raw/main/version.json", PROXY),
            (RELEASE, "invalid proxy"),
        ] {
            assert_eq!(rewrite_github_url(url, proxy), None);
        }
    }
}
