use clap::Args;
pub use maa_version::cli::Channel;
use serde::Deserialize;

use super::{normalize_url, return_true};

#[cfg_attr(test, derive(Debug, PartialEq))]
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

    pub fn with_args(mut self, args: &CommonArgs) -> Self {
        if let Some(channel) = args.channel {
            self.set_channel(channel);
        }
        if let Some(api_url) = args.api_url.as_ref() {
            self.set_api_url(api_url);
        }
        if let Some(download_url) = args.download_url.as_ref() {
            self.set_download_url(download_url);
        }
        self
    }
}

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Args, Default)]
pub struct CommonArgs {
    /// Channel to download prebuilt CLI binary
    ///
    /// There are three channels of maa-cli prebuilt binary: stable, beta and nightly.
    pub channel: Option<Channel>,
    /// Url of api to get version information
    ///
    /// This flag is used to set the URL of api to get version information.
    /// Default to <https://github.com/MaaAssistantArknights/maa-cli/raw/version/>.
    #[arg(long)]
    pub api_url: Option<String>,
    /// Url of download to download prebuilt CLI binary
    ///
    /// This flag is used to set the URL of download to download prebuilt CLI binary.
    /// Default to <https://github.com/MaaAssistantArknights/maa-cli/releases/download/>.
    #[arg(long)]
    pub download_url: Option<String>,
}

fn default_api_url() -> String {
    String::from("https://github.com/MaaAssistantArknights/maa-cli/raw/version/")
}

fn default_download_url() -> String {
    String::from("https://github.com/MaaAssistantArknights/maa-cli/releases/download/")
}

#[cfg_attr(test, derive(Debug, PartialEq))]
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

    #[test]
    fn with_args_overrides_only_present_fields() {
        let base: Config = toml::from_str(
            "channel = 'beta'\napi_url = 'https://base.example/api'\ndownload_url = 'https://base.example/dl'\n[components]\nbinary = false",
        )
        .unwrap();

        let cases = [
            (CommonArgs::default(), base.clone()),
            (
                CommonArgs {
                    channel: Some(Channel::Nightly),
                    ..Default::default()
                },
                Config {
                    channel: Channel::Nightly,
                    ..base.clone()
                },
            ),
            (
                CommonArgs {
                    api_url: Some("https://override.example/api/".to_string()),
                    ..Default::default()
                },
                Config {
                    api_url: "https://override.example/api/".to_string(),
                    ..base.clone()
                },
            ),
            (
                CommonArgs {
                    download_url: Some("https://override.example/dl/".to_string()),
                    ..Default::default()
                },
                Config {
                    download_url: "https://override.example/dl/".to_string(),
                    ..base.clone()
                },
            ),
            (
                CommonArgs {
                    channel: Some(Channel::Stable),
                    api_url: Some("https://all.example/api".to_string()),
                    download_url: Some("https://all.example/dl".to_string()),
                },
                Config {
                    channel: Channel::Stable,
                    api_url: "https://all.example/api".to_string(),
                    download_url: "https://all.example/dl".to_string(),
                    components: CLIComponents { binary: false },
                },
            ),
        ];

        for (args, expected) in cases {
            assert_eq!(base.clone().with_args(&args), expected, "args: {args:?}");
        }
    }
}
