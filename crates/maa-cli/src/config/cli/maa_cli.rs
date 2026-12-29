use clap::Args;
use maa_config::cli::maa_cli::{Channel, Config};

#[derive(Args, Default)]
#[cfg_attr(test, derive(Debug))]
pub struct CommonArgs {
    /// maa-cli release channel for this command
    ///
    /// Defaults to `cli.channel` in `cli.toml`, or stable if unset.
    /// This setting is independent of the MaaCore channel.
    pub channel: Option<Channel>,
    /// Override the maa-cli version lookup URL (`cli.api_url` in `cli.toml`)
    ///
    /// Defaults to <https://github.com/MaaAssistantArknights/maa-cli/raw/version/>.
    #[arg(long)]
    pub api_url: Option<String>,
    /// Override the base URL for maa-cli packages (`cli.download_url` in `cli.toml`)
    ///
    /// Defaults to <https://github.com/MaaAssistantArknights/maa-cli/releases/download/>.
    #[arg(long)]
    pub download_url: Option<String>,
}

impl CommonArgs {
    /// Returns the config with the settings given on the command line.
    pub fn apply(&self, mut config: Config) -> Config {
        if let Some(channel) = self.channel {
            config.set_channel(channel);
        }
        if let Some(api_url) = &self.api_url {
            config.set_api_url(api_url);
        }
        if let Some(download_url) = &self.download_url {
            config.set_download_url(download_url);
        }
        config
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn settings(config: &Config) -> (Channel, String, String, bool) {
        (
            config.channel(),
            config.api_url(),
            config.download_url().to_owned(),
            config.components().binary,
        )
    }

    #[test]
    fn arguments_override_only_present_fields() {
        let base: Config = toml::from_str(
            "channel = 'beta'\napi_url = 'https://base.example/api'\ndownload_url = 'https://base.example/dl'\n[components]\nbinary = false",
        )
        .unwrap();

        let build = |channel, api_url: &str, download_url: &str| {
            let mut config = base.clone();
            config.set_channel(channel);
            config.set_api_url(api_url);
            config.set_download_url(download_url);
            config
        };

        let cases = [
            (CommonArgs::default(), base.clone()),
            (
                CommonArgs {
                    channel: Some(Channel::Nightly),
                    ..Default::default()
                },
                build(
                    Channel::Nightly,
                    "https://base.example/api",
                    "https://base.example/dl",
                ),
            ),
            (
                CommonArgs {
                    api_url: Some("https://override.example/api/".to_string()),
                    ..Default::default()
                },
                build(
                    Channel::Beta,
                    "https://override.example/api/",
                    "https://base.example/dl",
                ),
            ),
            (
                CommonArgs {
                    download_url: Some("https://override.example/dl/".to_string()),
                    ..Default::default()
                },
                build(
                    Channel::Beta,
                    "https://base.example/api",
                    "https://override.example/dl/",
                ),
            ),
            (
                CommonArgs {
                    channel: Some(Channel::Stable),
                    api_url: Some("https://all.example/api".to_string()),
                    download_url: Some("https://all.example/dl".to_string()),
                },
                build(
                    Channel::Stable,
                    "https://all.example/api",
                    "https://all.example/dl",
                ),
            ),
        ];

        for (args, expected) in cases {
            assert_eq!(
                settings(&args.apply(base.clone())),
                settings(&expected),
                "args: {args:?}"
            );
        }
    }
}
