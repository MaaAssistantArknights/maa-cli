pub use maa_version::cli::Channel;
use serde::Deserialize;

use super::{normalize_url, return_true};

/// `cli` section of `cli.toml`.
#[cfg_attr(test, derive(Debug, PartialEq))]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[derive(Deserialize, Clone)]
pub struct Config {
    #[serde(default)]
    channel: Channel,
    #[serde(default = "default_api_url")]
    api_url: String,
    #[serde(default = "default_download_url")]
    download_url: String,
    #[serde(default)]
    components: CLIComponents,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            channel: Default::default(),
            api_url: default_api_url(),
            download_url: default_download_url(),
            components: Default::default(),
        }
    }
}

impl Config {
    pub fn channel(&self) -> Channel {
        self.channel
    }

    pub fn set_channel(&mut self, channel: Channel) -> &mut Self {
        self.channel = channel;
        self
    }

    pub fn api_url(&self) -> String {
        let api_url = normalize_url(&self.api_url);
        let index_file = self.channel().index_file();
        format!("{api_url}/{index_file}")
    }

    pub fn set_api_url(&mut self, api_url: impl ToString) -> &mut Self {
        self.api_url = api_url.to_string();
        self
    }

    pub fn download_url(&self) -> &str {
        normalize_url(&self.download_url)
    }

    pub fn set_download_url(&mut self, download_url: impl ToString) -> &mut Self {
        self.download_url = download_url.to_string();
        self
    }

    pub fn components(&self) -> &CLIComponents {
        &self.components
    }
}

fn default_api_url() -> String {
    String::from("https://github.com/MaaAssistantArknights/maa-cli/raw/version/")
}

fn default_download_url() -> String {
    String::from("https://github.com/MaaAssistantArknights/maa-cli/releases/download/")
}

/// Components of maa-cli to install.
#[cfg_attr(test, derive(Debug, PartialEq))]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[derive(Deserialize, Clone)]
pub struct CLIComponents {
    #[serde(default = "return_true")]
    pub binary: bool,
}

impl Default for CLIComponents {
    fn default() -> Self {
        Self { binary: true }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
pub mod tests {
    use super::*;

    pub fn example_config() -> Config {
        Config {
            channel: Channel::Nightly,
            api_url: "https://cdn.jsdelivr.net/gh/MaaAssistantArknights/maa-cli@vversion/"
                .to_string(),
            download_url: "https://github.com/MaaAssistantArknights/maa-cli/releases/download/"
                .to_string(),
            components: CLIComponents { binary: false },
        }
    }

    #[test]
    fn urls_and_component_defaults_from_toml() {
        for (toml, api_url, download_url, binary) in [
            (
                "",
                "https://github.com/MaaAssistantArknights/maa-cli/raw/version/stable.json",
                "https://github.com/MaaAssistantArknights/maa-cli/releases/download",
                true,
            ),
            (
                "channel = 'Beta'",
                "https://github.com/MaaAssistantArknights/maa-cli/raw/version/beta.json",
                "https://github.com/MaaAssistantArknights/maa-cli/releases/download",
                true,
            ),
            (
                "channel = 'nightly'\napi_url = 'https://foo.bar/cli/'\ndownload_url = 'https://foo.bar/download/'\n[components]\nbinary = false",
                "https://foo.bar/cli/nightly.json",
                "https://foo.bar/download",
                false,
            ),
        ] {
            let config: Config = toml::from_str(toml).unwrap();
            assert_eq!(config.api_url(), api_url, "toml: {toml}");
            assert_eq!(config.download_url(), download_url, "toml: {toml}");
            assert_eq!(config.components().binary, binary, "toml: {toml}");
        }
    }
}
