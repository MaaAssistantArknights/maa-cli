use clap::Args;
use maa_config::cli::maa_core::{Channel, Config};

#[derive(Args, Default)]
pub struct CommonArgs {
    /// MaaCore release channel for this command
    ///
    /// Defaults to `core.channel` in `cli.toml`, or stable if unset.
    /// The alpha channel is available only on Windows.
    pub channel: Option<Channel>,
    /// Skip the base resources bundled with MaaCore
    ///
    /// Use only if you manage compatible base resources separately.
    /// Set `core.components.resource = false` in `cli.toml` to make this permanent.
    /// This option does not disable the separate MaaResource update.
    #[arg(long)]
    pub no_resource: bool,
    /// Seconds to test each download mirror
    ///
    /// Defaults to `core.test_time` in `cli.toml`, or 3 seconds if unset.
    /// Set to 0 to skip speed tests.
    #[arg(short, long)]
    pub test_time: Option<u64>,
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
        if let Some(test_time) = self.test_time {
            config.set_test_time(test_time);
        }
        if let Some(api_url) = &self.api_url {
            config.set_api_url(api_url);
        }
        if self.no_resource {
            config.set_components(|components| components.resource = false);
        }
        config
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn settings(config: &Config) -> (Channel, u64, String, bool, bool) {
        (
            config.channel(),
            config.test_time(),
            config.api_url(),
            config.components().library,
            config.components().resource,
        )
    }

    #[test]
    fn arguments_override_only_requested_fields() {
        let base: Config = toml::from_str(
            "channel = 'beta'\ntest_time = 2\napi_url = 'https://base.example/core'\n[components]\nlibrary = false\nresource = true",
        )
        .unwrap();

        let with_channel = |channel| {
            let mut config = base.clone();
            config.set_channel(channel);
            config
        };
        let with_test_time = |test_time| {
            let mut config = base.clone();
            config.set_test_time(test_time);
            config
        };
        let with_api_url = |api_url: &str| {
            let mut config = base.clone();
            config.set_api_url(api_url);
            config
        };
        let without_resource = || {
            let mut config = base.clone();
            config.set_components(|components| components.resource = false);
            config
        };
        let mut all = base.clone();
        all.set_channel(Channel::Stable);
        all.set_test_time(5);
        all.set_api_url("https://all.example/");
        all.set_components(|components| components.resource = false);

        let cases = [
            (CommonArgs::default(), base.clone()),
            (
                CommonArgs {
                    channel: Some(Channel::Alpha),
                    ..Default::default()
                },
                with_channel(Channel::Alpha),
            ),
            (
                CommonArgs {
                    test_time: Some(0),
                    ..Default::default()
                },
                with_test_time(0),
            ),
            (
                CommonArgs {
                    api_url: Some("https://override.example/core/".to_string()),
                    ..Default::default()
                },
                with_api_url("https://override.example/core/"),
            ),
            (
                CommonArgs {
                    no_resource: true,
                    ..Default::default()
                },
                without_resource(),
            ),
            (
                CommonArgs {
                    channel: Some(Channel::Stable),
                    test_time: Some(5),
                    api_url: Some("https://all.example/".to_string()),
                    no_resource: true,
                },
                all,
            ),
        ];

        for (args, expected) in cases {
            assert_eq!(settings(&args.apply(base.clone())), settings(&expected));
        }
    }
}
