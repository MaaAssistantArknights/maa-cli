#![cfg_attr(coverage_nightly, feature(coverage_attribute))]
//! A simple crate to provide serde struct of version api json for both maa-cli and MaaCore.

use semver::Version;
use serde::{Deserialize, Serialize};

/// Common used version manifest struct for both CLI and MaaCore.
#[derive(Debug, Deserialize, Serialize, PartialEq)]
pub struct VersionManifest<D> {
    #[serde(deserialize_with = "deserialize_version")]
    pub version: Version,
    pub details: D,
}

fn deserialize_version<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Version, D::Error> {
    use serde::de::Error;
    let s = String::deserialize(de)?;
    let s = s.as_str();
    let s = s.strip_prefix('v').unwrap_or(s);
    Version::parse(s).map_err(D::Error::custom)
}

pub mod cli {
    pub use std::collections::BTreeMap as Map;

    use super::*;

    /// Release channel of maa-cli itself, independent of MaaCore's channels.
    ///
    /// Ordered from the most to the least stable.
    #[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
    #[cfg_attr(
        feature = "schema",
        derive(schemars::JsonSchema),
        schemars(schema_with = "channel_schema")
    )]
    #[derive(
        Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize,
    )]
    #[serde(rename_all = "lowercase")]
    pub enum Channel {
        #[default]
        #[serde(alias = "Stable")]
        Stable,
        #[serde(alias = "Beta")]
        Beta,
        /// Daily builds of the dev branch.
        // `alpha` is the former name, kept so existing configs keep working.
        #[serde(alias = "Nightly", alias = "alpha", alias = "Alpha")]
        #[cfg_attr(feature = "clap", value(alias = "alpha"))]
        Nightly,
    }

    impl Channel {
        pub fn as_str(self) -> &'static str {
            match self {
                Channel::Stable => "stable",
                Channel::Beta => "beta",
                Channel::Nightly => "nightly",
            }
        }

        /// Name of the version index file of this channel under the version api url.
        pub fn index_file(self) -> &'static str {
            match self {
                Channel::Stable => "stable.json",
                Channel::Beta => "beta.json",
                Channel::Nightly => "nightly.json",
            }
        }
    }

    impl std::fmt::Display for Channel {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.as_str())
        }
    }

    #[cfg(feature = "schema")]
    fn channel_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "enum": ["stable", "Stable", "beta", "Beta", "nightly", "Nightly", "alpha", "Alpha"],
        })
    }

    #[cfg_attr(test, derive(PartialEq, Eq))]
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Details {
        pub tag: String,
        pub commit: String,
        pub assets: Map<String, Asset>,
    }

    #[cfg_attr(test, derive(PartialEq, Eq))]
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Asset {
        pub name: String,
        pub size: u64,
        pub sha256sum: String,
    }
}

pub mod core {
    use super::*;

    #[cfg_attr(test, derive(PartialEq, Eq))]
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Details {
        pub assets: Vec<Asset>,
    }

    #[cfg_attr(test, derive(PartialEq, Eq))]
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Asset {
        pub name: String,
        pub size: u64,
        pub browser_download_url: String,
        #[serde(default)]
        pub mirrors: Vec<String>,
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::cli::Channel;

    #[test]
    fn manifest_version_accepts_optional_v_prefix_and_rejects_invalid() {
        for (input, expected) in [
            ("v1.2.3", Some("1.2.3")),
            ("1.2.3", Some("1.2.3")),
            ("v2.0.0-beta.1", Some("2.0.0-beta.1")),
            ("invalid", None),
            ("v", None),
        ] {
            let value = json!({ "version": input, "details": null });
            let parsed: Result<VersionManifest<()>, _> = serde_json::from_value(value);
            match expected {
                Some(version) => assert_eq!(
                    parsed.unwrap().version,
                    Version::parse(version).unwrap(),
                    "input: {input}"
                ),
                None => assert!(parsed.is_err(), "input: {input}"),
            }
        }
    }

    #[test]
    fn cli_channel_aliases_default_and_stability_order() {
        for (input, expected) in [
            ("stable", Channel::Stable),
            ("Stable", Channel::Stable),
            ("beta", Channel::Beta),
            ("Beta", Channel::Beta),
            ("nightly", Channel::Nightly),
            ("Nightly", Channel::Nightly),
            ("alpha", Channel::Nightly),
            ("Alpha", Channel::Nightly),
        ] {
            let parsed: Channel = serde_json::from_value(json!(input)).unwrap();
            assert_eq!(parsed, expected, "input: {input}");
        }
        assert_eq!(Channel::default(), Channel::Stable);
        assert!(Channel::Stable < Channel::Beta && Channel::Beta < Channel::Nightly);
    }
}
