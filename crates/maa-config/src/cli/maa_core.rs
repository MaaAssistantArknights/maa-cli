use serde::Deserialize;

use super::{normalize_url, return_true};

/// Release channel of MaaCore.
///
/// maa-cli has its own channels in the `cli` section.
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
#[cfg_attr(
    any(test, feature = "schema"),
    derive(schemars::JsonSchema),
    schemars(schema_with = "channel_schema")
)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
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

#[cfg(any(test, feature = "schema"))]
fn channel_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "string",
        "enum": ["Stable", "stable", "Beta", "beta", "Alpha", "alpha"],
    })
}

/// MaaCore section of `cli.toml`.
#[cfg_attr(test, derive(Debug, PartialEq))]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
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
}

fn default_test_time() -> u64 {
    3
}

fn default_api_url() -> String {
    String::from("https://api.maa.plus/MaaAssistantArknights/api/version/")
}

/// Components of MaaCore to install.
#[cfg_attr(test, derive(Debug, PartialEq))]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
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
}
