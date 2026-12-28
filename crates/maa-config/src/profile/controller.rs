//! Controller settings allowed by each device preset.

use maa_run_types::{AdbTouchMode, MuMuTouchMode, ScreencapMode};
use serde::Deserialize;

/// The controller of devices that MaaCore can only control through standard ADB.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(tag = "type", deny_unknown_fields)]
pub(super) enum AdbOnly {
    #[serde(rename = "ADB")]
    Adb(AdbConfig),
}

impl Default for AdbOnly {
    fn default() -> Self {
        Self::Adb(AdbConfig::default())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub(super) struct AdbConfig {
    /// The MaaCore connection configuration.
    pub config: Option<String>,
    pub touch_mode: AdbTouchMode,
    pub adb_lite: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(tag = "type", deny_unknown_fields)]
pub(super) enum AvdConfig {
    /// Use the bundled `ModAVDExtras` library or download it on first use.
    #[serde(rename = "ModAVD")]
    ModAvd {
        #[serde(default)]
        adb_lite: bool,
    },
    #[serde(rename = "ADB")]
    Adb {
        #[serde(default)]
        touch_mode: AdbTouchMode,
        #[serde(default)]
        adb_lite: bool,
    },
}

impl Default for AvdConfig {
    fn default() -> Self {
        Self::ModAvd { adb_lite: false }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(tag = "type", deny_unknown_fields)]
pub(super) enum MuMuConfig {
    MuMu {
        #[serde(default)]
        touch_mode: MuMuTouchMode,
        #[serde(default)]
        adb_lite: bool,
    },
    #[serde(rename = "ADB")]
    Adb {
        #[serde(default)]
        touch_mode: AdbTouchMode,
        #[serde(default)]
        adb_lite: bool,
    },
}

impl Default for MuMuConfig {
    fn default() -> Self {
        Self::MuMu {
            touch_mode: MuMuTouchMode::default(),
            adb_lite: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(tag = "type", deny_unknown_fields)]
pub(super) enum LdPlayerConfig {
    #[serde(rename = "LDPlayer")]
    LdPlayer(LdPlayerInput),
    #[serde(rename = "ADB")]
    Adb(LdPlayerInput),
}

impl Default for LdPlayerConfig {
    fn default() -> Self {
        Self::LdPlayer(LdPlayerInput::default())
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub(super) struct LdPlayerInput {
    pub touch_mode: AdbTouchMode,
    pub adb_lite: bool,
}

impl Default for LdPlayerInput {
    fn default() -> Self {
        Self {
            touch_mode: AdbTouchMode::MiniTouch,
            adb_lite: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(tag = "type", deny_unknown_fields)]
pub(super) enum PlayCoverConfig {
    PlayTools {
        #[serde(default)]
        screencap_mode: ScreencapMode,
    },
}

impl Default for PlayCoverConfig {
    fn default() -> Self {
        Self::PlayTools {
            screencap_mode: ScreencapMode::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(tag = "type", deny_unknown_fields)]
pub(super) enum Win32Config {
    Win32(maa_run_types::Win32Methods),
}

impl Default for Win32Config {
    fn default() -> Self {
        Self::Win32(Default::default())
    }
}
