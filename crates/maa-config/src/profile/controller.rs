//! Controller settings allowed by each device preset.

use maa_run_types::{
    Adb, AdbConnection, AdbTouchMode, AndroidNative, GenericController, LinuxControl, LinuxInput,
    LinuxScreencap, MaaFw, MuMuTouchMode, ScreencapMode,
};
use serde::Deserialize;

use super::Error;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(tag = "type", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "schema"), schemars(transform = crate::schema::controller_units))]
pub(super) enum GenericConfig {
    #[serde(rename = "ADB")]
    Adb(AdbConfig),
    MaaFw(MaaFwConfig),
}

impl Default for GenericConfig {
    fn default() -> Self {
        Self::Adb(AdbConfig::default())
    }
}

/// The ADB-only presets use the same options as a generic ADB device.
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
    /// A serial number or network address. Generic detects a single online device.
    address: Option<String>,
    /// The executable to use instead of the preset's adb.
    adb_path: Option<String>,
    /// The MaaCore connection configuration.
    config: Option<String>,
    touch_mode: AdbTouchMode,
    adb_lite: bool,
}

impl AdbConfig {
    pub fn resolve(
        &self,
        default_adb: impl FnOnce() -> String,
        default_config: &str,
        find_device: impl FnOnce(&str) -> Result<String, Error>,
    ) -> Result<GenericController, Error> {
        let adb_path = self.adb_path.clone().unwrap_or_else(default_adb);
        let address = match &self.address {
            Some(address) => address.clone(),
            None => find_device(&adb_path)?,
        };
        Ok(GenericController::Adb(Adb {
            adb: AdbConnection {
                adb_path,
                address,
                adb_lite: self.adb_lite,
            },
            config: self
                .config
                .clone()
                .unwrap_or_else(|| default_config.to_owned()),
            touch_mode: self.touch_mode,
        }))
    }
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
        address: Option<String>,
        #[serde(default)]
        screencap_mode: ScreencapMode,
    },
}

impl Default for PlayCoverConfig {
    fn default() -> Self {
        Self::PlayTools {
            address: None,
            screencap_mode: ScreencapMode::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(tag = "type", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "schema"), schemars(transform = crate::schema::controller_units))]
pub(super) enum WaydroidConfig {
    #[serde(rename = "ADB")]
    Adb {
        config: Option<String>,
        #[serde(default)]
        touch_mode: AdbTouchMode,
        #[serde(default)]
        adb_lite: bool,
    },
    MaaFw(LinuxUnit),
}

impl Default for WaydroidConfig {
    fn default() -> Self {
        Self::Adb {
            config: None,
            touch_mode: AdbTouchMode::default(),
            adb_lite: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(tag = "control_unit", deny_unknown_fields)]
pub(super) enum LinuxUnit {
    Linux {
        wayland_display: Option<String>,
        #[serde(default)]
        screencap: LinuxScreencap,
        #[serde(default)]
        input: LinuxInput,
    },
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(tag = "control_unit", deny_unknown_fields)]
pub(super) enum MaaFwConfig {
    Linux {
        #[serde(default)]
        target_is_pc: bool,
        wayland_display: Option<String>,
        #[serde(default)]
        screencap: LinuxScreencap,
        #[serde(default)]
        input: LinuxInput,
    },
    AndroidNative(AndroidNative),
}

impl MaaFwConfig {
    pub fn resolve(&self) -> MaaFw {
        match self {
            Self::Linux {
                target_is_pc,
                wayland_display,
                screencap,
                input,
            } => MaaFw::Linux {
                target_is_pc: *target_is_pc,
                control: LinuxControl {
                    wayland_display: wayland_display.clone(),
                    screencap: screencap.clone(),
                    input: input.clone(),
                },
            },
            Self::AndroidNative(config) => MaaFw::AndroidNative(config.clone()),
        }
    }
}
