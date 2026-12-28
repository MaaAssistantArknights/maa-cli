use clap::{Args, ValueEnum};
use serde::Deserialize;

use super::{normalize_url, return_true};

/// Release channel of MaaCore.
///
/// maa-cli has its own channels, see `maa_cli::Channel`.
#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(ValueEnum, Clone, Copy, Default, Deserialize)]
pub enum Channel {
    #[default]
    #[serde(alias = "stable")]
    Stable,
    #[serde(alias = "beta")]
    Beta,
    #[serde(alias = "alpha")]
    Alpha,
}

impl std::fmt::Display for Channel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Channel::Stable => write!(f, "stable"),
            Channel::Beta => write!(f, "beta"),
            Channel::Alpha => write!(f, "alpha"),
        }
    }
}

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Deserialize, Clone)]
pub struct Config {
    #[serde(default)]
    channel: Channel,
    #[serde(default = "default_test_time")]
    test_time: u64,
    #[serde(default = "default_api_url")]
    api_url: String,
    #[serde(default)]
    components: Components,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            channel: Default::default(),
            test_time: default_test_time(),
            api_url: default_api_url(),
            components: Default::default(),
        }
    }
}

impl Config {
    pub fn channel(&self) -> Channel {
        self.channel
    }

    pub fn set_channel(&mut self, channel: Channel) -> &Self {
        self.channel = channel;
        self
    }

    pub fn test_time(&self) -> u64 {
        self.test_time
    }

    pub fn set_test_time(&mut self, test_time: u64) -> &Self {
        self.test_time = test_time;
        self
    }

    pub fn api_url(&self) -> String {
        format!("{}/{}.json", normalize_url(&self.api_url), self.channel())
    }

    pub fn set_api_url(&mut self, api_url: impl ToString) -> &Self {
        self.api_url = api_url.to_string();
        self
    }

    pub fn components(&self) -> &Components {
        &self.components
    }

    pub fn set_components(&mut self, f: impl FnOnce(&mut Components)) -> &Self {
        f(&mut self.components);
        self
    }

    pub fn apply_args(mut self, args: &CommonArgs) -> Self {
        if let Some(channel) = args.channel {
            self.set_channel(channel);
        }
        if let Some(test_time) = args.test_time {
            self.set_test_time(test_time);
        }
        if let Some(api_url) = &args.api_url {
            self.set_api_url(api_url);
        }
        if args.no_resource {
            self.set_components(|components| components.resource = false);
        }
        self
    }
}

fn default_test_time() -> u64 {
    3
}

fn default_api_url() -> String {
    String::from("https://api.maa.plus/MaaAssistantArknights/api/version/")
}

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Deserialize, Clone)]
pub struct Components {
    #[serde(default = "return_true")]
    pub library: bool,
    #[serde(default = "return_true")]
    pub resource: bool,
}

impl Default for Components {
    fn default() -> Self {
        Components {
            library: true,
            resource: true,
        }
    }
}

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

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
pub mod tests {
    use super::*;

    pub fn example_config() -> Config {
        Config {
            channel: Channel::Beta,
            test_time: 0,
            api_url: "https://cdn.jsdelivr.net/gh/MaaAssistantArknights/MaaRelease@main/MaaAssistantArknights/api/version/".to_string(),
            components: Components {
                library: true,
                resource: true,
            },
        }
    }

    #[test]
    fn channel_spellings_and_api_urls() {
        for (input, channel, file) in [
            ("stable", Channel::Stable, "stable.json"),
            ("Stable", Channel::Stable, "stable.json"),
            ("beta", Channel::Beta, "beta.json"),
            ("Beta", Channel::Beta, "beta.json"),
            ("alpha", Channel::Alpha, "alpha.json"),
            ("Alpha", Channel::Alpha, "alpha.json"),
        ] {
            let config: Config = toml::from_str(&format!("channel = '{input}'")).unwrap();
            assert_eq!(config.channel(), channel, "input: {input}");
            assert_eq!(
                config.api_url(),
                format!("https://api.maa.plus/MaaAssistantArknights/api/version/{file}"),
                "input: {input}"
            );
        }

        let custom: Config =
            toml::from_str("channel = 'alpha'\napi_url = 'https://foo.bar/api/'").unwrap();
        assert_eq!(custom.api_url(), "https://foo.bar/api/alpha.json");

        for invalid in ["nightly", "unknown"] {
            assert!(
                toml::from_str::<Config>(&format!("channel = '{invalid}'")).is_err(),
                "input: {invalid}"
            );
        }
    }

    #[test]
    fn apply_args_overrides_only_requested_fields() {
        let base: Config = toml::from_str(
            "channel = 'beta'\ntest_time = 2\napi_url = 'https://base.example/core'\n[components]\nlibrary = false\nresource = true",
        )
        .unwrap();

        let cases = [
            (CommonArgs::default(), base.clone()),
            (
                CommonArgs {
                    channel: Some(Channel::Alpha),
                    ..Default::default()
                },
                Config {
                    channel: Channel::Alpha,
                    ..base.clone()
                },
            ),
            (
                CommonArgs {
                    test_time: Some(0),
                    ..Default::default()
                },
                Config {
                    test_time: 0,
                    ..base.clone()
                },
            ),
            (
                CommonArgs {
                    api_url: Some("https://override.example/core/".to_string()),
                    ..Default::default()
                },
                Config {
                    api_url: "https://override.example/core/".to_string(),
                    ..base.clone()
                },
            ),
            (
                CommonArgs {
                    no_resource: true,
                    ..Default::default()
                },
                Config {
                    components: Components {
                        library: false,
                        resource: false,
                    },
                    ..base.clone()
                },
            ),
            (
                CommonArgs {
                    channel: Some(Channel::Stable),
                    test_time: Some(5),
                    api_url: Some("https://all.example/".to_string()),
                    no_resource: true,
                },
                Config {
                    channel: Channel::Stable,
                    test_time: 5,
                    api_url: "https://all.example/".to_string(),
                    components: Components {
                        library: false,
                        resource: false,
                    },
                },
            ),
        ];

        for (args, expected) in cases {
            assert_eq!(base.clone().apply_args(&args), expected);
        }
    }
}
