pub mod hot_update;
pub mod maa_cli;
pub mod maa_core;
pub mod resource;
pub mod secret;

use serde::Deserialize;

/// Configuration for the CLI (`cli.toml`).
#[cfg_attr(test, derive(Debug, PartialEq))]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[derive(Deserialize, Default)]
pub struct CLIConfig {
    /// GitHub proxy prefix for accelerating downloads.
    ///
    /// When set, GitHub release download URLs (`github.com/*/releases/download/*`)
    /// will be transparently rewritten through this proxy.
    github_proxy: Option<String>,
    /// MaaCore configuration
    #[serde(default)]
    core: maa_core::Config,
    /// maa-cli self-update configuration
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
            .map(|proxy| normalize_url(proxy.trim()))
            .filter(|s| !s.is_empty())
    }

    pub fn core_config(&self) -> maa_core::Config {
        self.core.clone()
    }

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
            toml::from_str(include_str!("../../../../examples/cli.toml")).unwrap();

        let expect = CLIConfig {
            github_proxy: None,
            core: maa_core::tests::example_config(),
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
                "github_proxy = ' https://config.example/// '",
                Some("https://config.example"),
            ),
        ] {
            let config: CLIConfig = toml::from_str(toml).unwrap();
            assert_eq!(config.github_proxy(), expected, "toml: {toml}");
        }
    }
}
