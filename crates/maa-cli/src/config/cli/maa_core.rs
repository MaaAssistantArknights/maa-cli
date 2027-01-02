use clap::Args;
use maa_config::cli::maa_core::{Channel, Config};

#[derive(Args, Default)]
pub struct CommonArgs {
    /// MaaCore release channel for this command
    ///
    /// Defaults to `core.channel` in `cli.toml`, or stable if unset.
    /// The alpha channel is available only on Windows.
    pub channel: Option<Channel>,
    /// Override the MaaCore version lookup URL (`core.api_url` in `cli.toml`)
    #[arg(long)]
    pub api_url: Option<String>,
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
        config
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn arguments_override_only_requested_fields() {
        let base: Config = toml::from_str(
            "channel = 'beta'\ntest_time = 2\napi_url = 'https://base.example/core'",
        )
        .unwrap();

        for (channel, api_url, expected_channel, expected_url) in [
            (
                None,
                None,
                Channel::Beta,
                "https://base.example/core/beta.json",
            ),
            (
                Some(Channel::Alpha),
                None,
                Channel::Alpha,
                "https://base.example/core/alpha.json",
            ),
            (
                None,
                Some("https://override.example/"),
                Channel::Beta,
                "https://override.example/beta.json",
            ),
            (
                Some(Channel::Stable),
                Some("https://all.example/"),
                Channel::Stable,
                "https://all.example/stable.json",
            ),
        ] {
            let args = CommonArgs {
                channel,
                api_url: api_url.map(str::to_owned),
            };
            let config = args.apply(base.clone());
            assert_eq!(config.channel(), expected_channel);
            assert_eq!(config.api_url(), expected_url);
        }
    }
}
