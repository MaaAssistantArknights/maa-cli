use std::{
    fmt,
    hash::{DefaultHasher, Hash, Hasher},
};

use maa_worker::{CoreSpec, InstanceOptions};
use serde::{Deserialize, Serialize};

/// What to load and which device to control.
///
/// All paths, addresses and defaults are resolved by the frontend.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceSpec {
    pub core: CoreSpec,
    #[serde(default)]
    pub instance: InstanceOptions,
    pub connection: ConnectionPlan,
    /// Whether tasks continue after the game has lost its connection to the server.
    #[serde(default = "default_auto_reconnect")]
    pub auto_reconnect: bool,
    /// The profile this was built from, for frontends that select devices by profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}

fn default_auto_reconnect() -> bool {
    true
}

/// How to reach the device. The fields are passed to MaaCore unchanged.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum ConnectionPlan {
    Adb {
        adb_path: String,
        address: String,
        config: String,
    },
    /// The address is only known once the Waydroid session is running.
    Waydroid {
        adb_path: String,
        config: String,
    },
    PlayCover {
        address: String,
        config: String,
    },
}

/// Identifies a [`DeviceSpec`] by its content.
///
/// Only the daemon computes it. The value may change between builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DeviceId(pub u32);

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl DeviceSpec {
    pub fn id(&self) -> DeviceId {
        // Unlike the hasher of a `HashMap`, this one has no random seed.
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        DeviceId(hasher.finish() as u32)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::json;

    use super::*;

    fn spec() -> DeviceSpec {
        serde_json::from_value(json!({
            "core": {
                "library": "/lib/libMaaCore.so",
                "user_dir": "/state",
                "ocr": null,
                "resources": ["/data"],
            },
            "connection": {
                "Adb": { "adb_path": "adb", "address": "127.0.0.1:5555", "config": "General" },
            },
        }))
        .unwrap()
    }

    #[test]
    fn id_depends_on_content() {
        assert_eq!(spec().id(), spec().id());

        let named = DeviceSpec {
            profile: Some("main".to_owned()),
            ..spec()
        };
        assert_ne!(named.id(), spec().id());
    }

    #[test]
    fn id_is_a_number() {
        let id = spec().id();
        assert_eq!(serde_json::to_value(id).unwrap(), json!(id.0));
        assert_eq!(id.to_string(), id.0.to_string());
    }

    #[test]
    fn spec_survives_serialization() {
        let value = serde_json::to_value(spec()).unwrap();
        assert_eq!(serde_json::from_value::<DeviceSpec>(value).unwrap(), spec());
    }
}
