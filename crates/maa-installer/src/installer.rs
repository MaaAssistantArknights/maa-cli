//! High-level installer that orchestrates the download and extraction process.
//!
//! This module provides a builder-style API for setting up and executing
//! installations with progress reporting.

use std::{
    borrow::Cow,
    fs::File,
    path::{Path, PathBuf},
    time::Duration,
};

use indicatif::{ProgressBar, ProgressStyle};
use semver::Version;

use crate::{
    download::{DownloadOptions, download, etag::download_with_etag},
    error::{Result, WithDesc},
    extract::ArchiveFile,
    manifest::{Asset, Manifest},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UpdatePolicy {
    Newer,
    Different,
    SameOrNewer,
}

pub struct Installer<'a, M, MP, E> {
    agent: &'a reqwest::Client,
    github_proxy: Option<&'a str>,
    manifest_url: Cow<'a, str>,
    manifest_processor: MP,
    test_duration: u64,
    current_version: Option<&'a Version>,
    policy: UpdatePolicy,
    extractor: E,
    progress_style: InstallerStyle,
    previous: Option<(&'a Path, &'a Path)>,
    min_check_interval: Option<Duration>,
    _marker: std::marker::PhantomData<M>,
}

pub struct InstallerStyle {
    spinner_style: ProgressStyle,
    bar_style: ProgressStyle,
}

impl Default for InstallerStyle {
    fn default() -> Self {
        const PROGRESS_BAR: &str =
            "{spinner} [{elapsed_precise}] [{bar:40}] {percent}% {bytes}/{total_bytes} ETA {eta}";
        const TICK_CHARS: &str = "⠁⠁⠉⠙⠚⠒⠂⠂⠒⠲⠴⠤⠄⠄⠤⠠⠠⠤⠦⠖⠒⠐⠐⠒⠓⠋⠉⠈⠈✔";
        const PROGRESS_CHARS: &str = "=> ";
        InstallerStyle {
            spinner_style: ProgressStyle::default_spinner().tick_chars(TICK_CHARS),
            bar_style: ProgressStyle::with_template(PROGRESS_BAR)
                .expect("static template string should be valid")
                .progress_chars(PROGRESS_CHARS)
                .tick_chars(TICK_CHARS),
        }
    }
}

impl InstallerStyle {
    pub fn new(spinner_style: ProgressStyle, bar_style: ProgressStyle) -> Self {
        InstallerStyle {
            spinner_style,
            bar_style,
        }
    }

    pub fn init_spinner(&self) -> ProgressBar {
        ProgressBar::no_length().with_style(self.spinner_style.clone())
    }

    pub fn init_bar(&self) -> ProgressBar {
        ProgressBar::no_length().with_style(self.bar_style.clone())
    }
}

impl<'a, M, MP, E> Installer<'a, M, MP, E>
where
    M: Manifest,
    MP: FnOnce(File) -> Result<M>,
    E: FnMut(&Path) -> Option<PathBuf>,
{
    pub fn new(
        agent: &'a reqwest::Client,
        manifest_url: impl Into<Cow<'a, str>>,
        manifest_processor: MP,
        extractor: E,
    ) -> Self {
        Self {
            agent,
            github_proxy: None,
            manifest_url: manifest_url.into(),
            manifest_processor,
            extractor,
            test_duration: 0,
            current_version: None,
            policy: UpdatePolicy::Newer,
            progress_style: InstallerStyle::default(),
            previous: None,
            min_check_interval: None,
            _marker: std::marker::PhantomData,
        }
    }

    /// Sets the proxy prefix without trailing slashes for GitHub release downloads.
    pub fn with_github_proxy(mut self, proxy: Option<&'a str>) -> Self {
        self.github_proxy = proxy;
        self
    }

    /// Shares the unchanged files, see [`ArchiveFile::with_previous`].
    pub fn with_previous(mut self, root: &'a Path, previous: &'a Path) -> Self {
        self.previous = Some((root, previous));
        self
    }

    pub fn with_progress_style(mut self, style: InstallerStyle) -> Self {
        self.progress_style = style;
        self
    }

    pub fn with_test_duration(mut self, test_duration: u64) -> Self {
        self.test_duration = test_duration;
        self
    }

    pub fn with_current_version(mut self, current_version: &'a Version) -> Self {
        self.current_version = Some(current_version);
        self
    }

    /// Install the manifest version even if it is older than the current version.
    pub fn with_allow_downgrade(mut self, allow_downgrade: bool) -> Self {
        self.policy = if allow_downgrade {
            UpdatePolicy::Different
        } else {
            UpdatePolicy::Newer
        };
        self
    }

    /// Reinstalls an incomplete version without accepting an older release.
    pub fn with_incomplete_version(mut self, version: &'a Version) -> Self {
        self.current_version = Some(version);
        self.policy = UpdatePolicy::SameOrNewer;
        self
    }

    pub fn with_min_check_interval(mut self, interval: Duration) -> Self {
        self.min_check_interval = Some(interval);
        self
    }

    /// Downloads and extracts the package.
    ///
    /// Returns its version, or `None` if there is nothing to install.
    pub async fn exec(self, cache_dir: &Path, manifest_name: &str) -> Result<Option<Version>> {
        let fetching_ui = self.progress_style.init_spinner();

        // Fetch and process manifest
        fetching_ui.set_message("Fetching version manifest...");

        let manifest_path = cache_dir.join(manifest_name);
        download_with_etag(
            self.agent,
            &self.manifest_url,
            &manifest_path,
            self.min_check_interval,
        )
        .await
        .with_desc("Failed to fetch version manifest")?;

        let manifest_file = File::open(&manifest_path)?;
        let manifest = (self.manifest_processor)(manifest_file)?;

        // Check if we need update
        if let Some(current_version) = self.current_version
            && !self
                .policy
                .should_update(current_version, manifest.version())
        {
            fetching_ui
                .finish_with_message(format_skipped_message(current_version, manifest.version()));
            return Ok(None);
        }

        // Check if asset exists
        let asset = manifest.asset();
        let asset = if let Some(asset) = asset {
            fetching_ui.finish_with_message(format_fetched_message(
                self.current_version,
                manifest.version(),
            ));
            asset
        } else {
            fetching_ui.finish_with_message("No asset found for current platform");
            return Ok(None);
        };

        // Download asset
        let dest = cache_dir.join(asset.name());
        let mut url = asset.url();
        if let Some(proxy) = self.github_proxy
            && let Some(rewritten) = rewrite_github_url(&url, proxy)
        {
            url = Cow::Owned(rewritten);
        }
        let download_opts = DownloadOptions::new(url, self.test_duration, asset.mirror_opts());
        download(
            self.agent,
            download_opts,
            &dest,
            &self.progress_style,
            asset.verifier()?,
        )
        .await?;

        // Extract asset
        let extract_ui = self.progress_style.init_spinner();
        let mut archive = ArchiveFile::new(&dest);
        if let Some((root, previous)) = self.previous {
            archive = archive.with_previous(root, previous);
        }
        archive.extract(extract_ui.clone(), self.extractor)?;
        extract_ui.finish_with_message("Extraction completed successfully!");

        Ok(Some(manifest.version().clone()))
    }
}

/// Prefixes a GitHub release download URL with the proxy, returning `None` for other URLs or an
/// invalid proxy. The proxy prefix must omit trailing slashes.
pub fn rewrite_github_url(url: &str, proxy: &str) -> Option<String> {
    let rest = url.strip_prefix("https://github.com/")?;
    if !rest.contains("/releases/download/") {
        return None;
    }
    let url = format!("{proxy}/{url}");
    reqwest::Url::parse(&url).ok()?;
    Some(url)
}

impl UpdatePolicy {
    fn should_update(self, current: &Version, latest: &Version) -> bool {
        match self {
            Self::Newer => latest > current,
            Self::Different => latest != current,
            Self::SameOrNewer => latest >= current,
        }
    }
}

fn format_skipped_message(current_version: &Version, latest_version: &Version) -> String {
    if current_version == latest_version {
        "Fetched version manifest, already up-to-date!".to_owned()
    } else {
        format!(
            "Fetched version manifest, current v{current_version} is newer than v{latest_version}, skipping"
        )
    }
}

fn format_fetched_message(current_version: Option<&Version>, latest_version: &Version) -> String {
    match current_version {
        Some(current_version) => {
            format!("Fetched version manifest, update from v{current_version} to v{latest_version}")
        }
        None => format!("Fetched version manifest, found v{latest_version}"),
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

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
    fn invalid_proxy_is_ignored() {
        let url = "https://github.com/a/b/releases/download/v1/file";
        assert_eq!(rewrite_github_url(url, "invalid proxy"), None);
    }

    #[test]
    fn test_installer_style() {
        // Test that default style creates progress bars with valid configuration
        let style = InstallerStyle::default();
        let _ = style.init_spinner();
        let _ = style.init_bar();

        // Test custom style produces functional progress bars
        let custom_spinner = ProgressStyle::default_spinner().tick_chars("⠁⠂⠄");
        let custom_bar = ProgressStyle::with_template("{bar} {percent}%")
            .expect("valid template")
            .progress_chars("=> ");
        let _ = InstallerStyle::new(custom_spinner, custom_bar);
        let _ = style.init_spinner();
        let _ = style.init_bar();
    }

    #[test]
    fn test_fetched_manifest_message() {
        let current_version = Version::new(1, 2, 3);
        let latest_version = Version::new(2, 0, 0);

        assert_eq!(
            format_fetched_message(Some(&current_version), &latest_version),
            "Fetched version manifest, update from v1.2.3 to v2.0.0"
        );
        assert_eq!(
            format_fetched_message(None, &latest_version),
            "Fetched version manifest, found v2.0.0"
        );
    }

    #[test]
    fn test_should_update() {
        let older = Version::new(0, 7, 0);
        let newer = Version::parse("0.8.0-nightly.1").expect("valid version");

        for policy in [
            UpdatePolicy::Newer,
            UpdatePolicy::Different,
            UpdatePolicy::SameOrNewer,
        ] {
            assert!(policy.should_update(&older, &newer));
            assert_eq!(
                policy.should_update(&older, &older),
                policy == UpdatePolicy::SameOrNewer
            );
            assert_eq!(
                policy.should_update(&newer, &older),
                policy == UpdatePolicy::Different
            );
        }
    }

    #[test]
    fn test_skipped_message() {
        let older = Version::new(0, 7, 0);
        let newer = Version::parse("0.8.0-nightly.1").expect("valid version");

        assert_eq!(
            format_skipped_message(&older, &older),
            "Fetched version manifest, already up-to-date!"
        );
        assert_eq!(
            format_skipped_message(&newer, &older),
            "Fetched version manifest, current v0.8.0-nightly.1 is newer than v0.7.0, skipping"
        );
    }

    // Test helper types
    struct TestManifest {
        version: Version,
    }

    impl Manifest for TestManifest {
        type Asset<'a>
            = TestAsset
        where
            Self: 'a;

        fn version(&self) -> &Version {
            &self.version
        }

        fn asset(&self) -> Option<Self::Asset<'_>> {
            None
        }
    }

    struct TestAsset;

    impl Asset for TestAsset {
        type Verifier = crate::verify::SizeVerifier;

        fn name(&self) -> &str {
            "test.zip"
        }

        fn url(&self) -> Cow<'_, str> {
            Cow::Borrowed("https://example.com/test.zip")
        }

        fn verifier(&self) -> Result<Self::Verifier> {
            Ok(crate::verify::SizeVerifier::new(1024))
        }
    }

    #[test]
    fn test_installer_builder() {
        let agent = reqwest::Client::new();
        let version_1_2_3 = Version::new(1, 2, 3);
        let version_2_0_0 = Version::new(2, 0, 0);

        // Test default values after construction
        let installer = Installer::new(
            &agent,
            "https://example.com/manifest.json",
            |_body| -> Result<TestManifest> { unreachable!() },
            |_path| None,
        );
        assert_eq!(installer.test_duration, 0);
        assert_eq!(installer.current_version, None);
        assert_eq!(installer.policy, UpdatePolicy::Newer);
        assert!(installer.min_check_interval.is_none());

        // Test with_test_duration sets the correct value
        let installer = Installer::new(
            &agent,
            "https://example.com/manifest.json",
            |_body| -> Result<TestManifest> { unreachable!() },
            |_path| None,
        )
        .with_test_duration(10);
        assert_eq!(installer.test_duration, 10);

        // Test with_current_version sets the correct reference
        let installer = Installer::new(
            &agent,
            "https://example.com/manifest.json",
            |_body| -> Result<TestManifest> { unreachable!() },
            |_path| None,
        )
        .with_current_version(&version_1_2_3);
        assert_eq!(installer.current_version, Some(&version_1_2_3));
        assert_eq!(installer.current_version.unwrap(), &Version::new(1, 2, 3));

        // Test method chaining preserves all configured values
        let installer = Installer::new(
            &agent,
            "https://example.com/manifest.json",
            |_body| -> Result<TestManifest> { unreachable!() },
            |_path| None,
        )
        .with_test_duration(5)
        .with_current_version(&version_2_0_0)
        .with_allow_downgrade(true)
        .with_progress_style(InstallerStyle::default())
        .with_min_check_interval(Duration::from_secs(300));

        assert_eq!(installer.test_duration, 5);
        assert_eq!(installer.current_version, Some(&version_2_0_0));
        assert_eq!(installer.current_version.unwrap(), &Version::new(2, 0, 0));
        assert_eq!(installer.policy, UpdatePolicy::Different);
        assert_eq!(installer.min_check_interval, Some(Duration::from_secs(300)));
    }
}
