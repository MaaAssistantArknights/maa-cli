use clap::Args;
use maa_config::cli::maa_core::{Channel, Config};

#[derive(Args, Default)]
pub struct CommonArgs {
    /// Channel to download prebuilt package
    ///
    /// There are three channels of maa-core prebuilt packages,
    /// stable, beta and alpha.
    /// The default channel is stable, you can use this flag to change the channel.
    /// If you want to use the latest features of maa-core,
    /// you can use beta or alpha channel.
    /// You can also configure the default channel
    /// in the cli configure file `$MAA_CONFIG_DIR/cli.toml` with the key `maa_core.channel`.
    /// Note: the alpha channel is only available for windows.
    pub channel: Option<Channel>,
    /// Do not install resource
    ///
    /// By default, resources are shipped with maa-core,
    /// and we will install them when installing maa-core.
    /// If you do not want to install resource,
    /// you can use this flag to disable it.
    /// You can also configure the default value in the cli configure file
    /// `$MAA_CONFIG_DIR/cli.toml` with the key `maa_core.component.resource`;
    /// set it to false to disable installing resource by default.
    /// This is useful when you want to install maa-core only.
    /// For my own, I will use this flag to install maa-core,
    /// because I use the latest resource from github,
    /// and this flag can avoid the resource being overwritten.
    /// Note: if you use resources that too new or too old,
    /// you may encounter some problems.
    /// Use at your own risk.
    #[arg(long)]
    pub no_resource: bool,
    /// Time to test download speed
    ///
    /// There are several mirrors of maa-core prebuilt packages.
    /// This command will test the download speed of these mirrors,
    /// and choose the fastest one to download.
    /// This flag is used to set the time in seconds to test download speed.
    /// If test time is 0, speed test will be skipped.
    #[arg(short, long)]
    pub test_time: Option<u64>,
    /// URL of api to get version information
    ///
    /// This flag is used to set the URL of api to get version information.
    /// It can also be changed by environment variable `MAA_API_URL`.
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
