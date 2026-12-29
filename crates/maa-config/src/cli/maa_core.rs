use serde::Deserialize;

use super::normalize_url;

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
}

impl Default for Config {
    fn default() -> Self {
        Config {
            channel: Default::default(),
            test_time: default_test_time(),
            api_url: default_api_url(),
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
}

fn default_test_time() -> u64 {
    3
}

fn default_api_url() -> String {
    String::from("https://api.maa.plus/MaaAssistantArknights/api/version/")
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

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
