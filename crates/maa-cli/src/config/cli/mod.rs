#[cfg(feature = "cli_installer")]
pub mod maa_cli;
#[cfg(feature = "core_installer")]
pub mod maa_core;

pub mod resource;
pub mod secret;

pub mod hot_update;

use serde::Deserialize;

/// Configuration for the CLI (cli.toml)
#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Deserialize, Default)]
pub struct CLIConfig {
    /// GitHub proxy prefix for accelerating downloads.
    ///
    /// When set, GitHub release download URLs (`github.com/*/releases/download/*`)
    /// will be transparently rewritten through this proxy.
    github_proxy: Option<String>,
    /// MaaCore configuration
    #[cfg(feature = "core_installer")]
    #[serde(default)]
    core: maa_core::Config,
    #[cfg(feature = "cli_installer")]
    #[serde(default)]
    cli: maa_cli::Config,
    #[serde(default)]
    resource: resource::Config,
    #[serde(default)]
    hot_update: hot_update::Config,
}

impl CLIConfig {
    /// Get the GitHub proxy prefix.
    ///
    /// Returns the configured value, if non-empty.
    /// Trailing slashes are stripped.
    pub fn github_proxy(&self) -> Option<&str> {
        self.github_proxy
            .as_deref()
            .map(normalize_url)
            .filter(|s| !s.is_empty())
    }

    #[cfg(feature = "core_installer")]
    pub fn core_config(&self) -> maa_core::Config {
        self.core.clone()
    }

    #[cfg(feature = "cli_installer")]
    pub fn cli_config(&self) -> maa_cli::Config {
        self.cli.clone()
    }

    pub fn resource_config(&self) -> resource::Config {
        self.resource.clone()
    }

    pub fn hot_update_config(&self) -> &hot_update::Config {
        &self.hot_update
    }
}

fn return_true() -> bool {
    true
}

/// Normalize URL by removing trailing slash
fn normalize_url(url: &str) -> &str {
    url.trim_end_matches('/')
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn deserialize_example() {
        let config: CLIConfig =
            toml::from_str(&std::fs::read_to_string("./config_examples/cli.toml").unwrap())
                .unwrap();

        let expect = CLIConfig {
            github_proxy: None,
            #[cfg(feature = "core_installer")]
            core: maa_core::tests::example_config(),
            #[cfg(feature = "cli_installer")]
            cli: maa_cli::tests::example_config(),
            hot_update: hot_update::tests::example_config(),
            resource: resource::tests::example_config(),
        };

        assert_eq!(config, expect);
    }

    #[test]
    fn github_proxy_normalizes_trailing_slashes_and_empty_values() {
        for (toml, expected) in [
            ("", None),
            ("github_proxy = ''", None),
            ("github_proxy = '/'", None),
            (
                "github_proxy = 'https://config.example'",
                Some("https://config.example"),
            ),
            (
                "github_proxy = 'https://config.example/'",
                Some("https://config.example"),
            ),
            (
                "github_proxy = 'https://config.example///'",
                Some("https://config.example"),
            ),
        ] {
            let config: CLIConfig = toml::from_str(toml).unwrap();
            assert_eq!(config.github_proxy(), expected, "toml: {toml}");
        }
    }
}
