use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::normalize_url;

/// Hot update section of `cli.toml`.
#[cfg_attr(test, derive(Debug, PartialEq))]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[derive(Deserialize, Clone)]
pub struct Config {
    #[serde(default = "default_api_url")]
    api_url: String,
    /// Check interval in seconds (0 to disable caching)
    #[serde(default = "default_check_interval")]
    check_interval: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            api_url: default_api_url(),
            check_interval: default_check_interval(),
        }
    }
}

fn default_api_url() -> String {
    "https://api.maa.plus/MaaAssistantArknights/api".to_string()
}

fn default_check_interval() -> u64 {
    600 // 10 min in seconds
}

impl Config {
    const RESOURCE_TARGETS: [&[&str]; 6] = [
        &[],
        &["platform_diff", "iOS", "resource"],
        &["global", "YoStarEN", "resource"],
        &["global", "YoStarJP", "resource"],
        &["global", "YoStarKR", "resource"],
        &["global", "txwy", "resource"],
    ];

    pub fn api_url(&self) -> &str {
        normalize_url(&self.api_url)
    }

    pub fn check_interval(&self) -> Option<std::time::Duration> {
        if self.check_interval == 0 {
            None
        } else {
            Some(std::time::Duration::from_secs(self.check_interval))
        }
    }

    pub fn resource_files(&self, root: &Path) -> impl Iterator<Item = PathBuf> {
        let resource_dir = root.to_path_buf();
        Self::RESOURCE_TARGETS.iter().map(move |target| {
            resource_dir
                .clone()
                .join_iter(target.iter())
                .join_iter(["tasks", "tasks.json"].iter())
        })
    }

    pub fn activity_url(&self) -> String {
        Url(self.api_url().to_owned())
            .join_iter(["gui", "StageActivityV2.json"].iter())
            .0
    }

    pub fn resource_urls(&self) -> impl Iterator<Item = String> {
        let resource_url = format!("{}/resource", self.api_url());
        Self::RESOURCE_TARGETS.iter().map(move |target| {
            Url(resource_url.clone())
                .join_iter(target.iter())
                .join_iter(["tasks.json"])
                .0
        })
    }
}

trait JoinIter<C> {
    fn join_iter(self, iter: impl IntoIterator<Item = C>) -> Self;
}

impl<P: AsRef<Path>> JoinIter<P> for PathBuf {
    fn join_iter(mut self, iter: impl IntoIterator<Item = P>) -> PathBuf {
        for path in iter {
            self.push(path);
        }
        self
    }
}

struct Url(String);

impl<P: AsRef<str>> JoinIter<P> for Url {
    fn join_iter(self, iter: impl IntoIterator<Item = P>) -> Url {
        let mut s = self.0;
        for comp in iter {
            s.push('/');
            s.push_str(comp.as_ref());
        }
        Url(s)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
pub mod tests {
    use std::time::Duration;

    use super::*;

    pub fn example_config() -> Config {
        Config {
            api_url: "https://cdn.jsdelivr.net/gh/MaaAssistantArknights/MaaRelease@main/MaaAssistantArknights/api".to_string(),
            check_interval: 3600, // 1 hour
        }
    }

    #[test]
    fn check_interval_zero_disables_cache() {
        for (toml, expected_secs) in [
            ("", Some(600)),
            ("check_interval = 0", None),
            ("check_interval = 3600", Some(3600)),
        ] {
            let config: Config = toml::from_str(toml).unwrap();
            assert_eq!(
                config.check_interval().map(|interval| interval.as_secs()),
                expected_secs,
                "toml: {toml}"
            );
        }
        assert_eq!(
            Config::default().check_interval(),
            Some(Duration::from_secs(600))
        );
    }

    #[test]
    fn resource_files_and_urls_stay_in_sync() {
        let expected = [
            (
                "tasks/tasks.json",
                "https://api.example.com/resource/tasks.json",
            ),
            (
                "platform_diff/iOS/resource/tasks/tasks.json",
                "https://api.example.com/resource/platform_diff/iOS/resource/tasks.json",
            ),
            (
                "global/YoStarEN/resource/tasks/tasks.json",
                "https://api.example.com/resource/global/YoStarEN/resource/tasks.json",
            ),
            (
                "global/YoStarJP/resource/tasks/tasks.json",
                "https://api.example.com/resource/global/YoStarJP/resource/tasks.json",
            ),
            (
                "global/YoStarKR/resource/tasks/tasks.json",
                "https://api.example.com/resource/global/YoStarKR/resource/tasks.json",
            ),
            (
                "global/txwy/resource/tasks/tasks.json",
                "https://api.example.com/resource/global/txwy/resource/tasks.json",
            ),
        ];

        for base in ["https://api.example.com", "https://api.example.com/"] {
            let config: Config = toml::from_str(&format!("api_url = '{base}'")).unwrap();
            let root = Path::new("/hot-update");
            let files: Vec<_> = config.resource_files(root).collect();
            let urls: Vec<_> = config.resource_urls().collect();
            assert_eq!(files.len(), expected.len());
            assert_eq!(urls.len(), expected.len());
            for ((file, url), (expected_file, expected_url)) in
                files.iter().zip(&urls).zip(expected)
            {
                assert_eq!(file, &root.join(expected_file));
                assert_eq!(url, expected_url);
            }
            assert_eq!(
                config.activity_url(),
                "https://api.example.com/gui/StageActivityV2.json"
            );
        }
    }
}
