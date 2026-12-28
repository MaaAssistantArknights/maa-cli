//! Parameters for a single connection to a running target.

use std::num::NonZeroU32;

use maa_types::ClientType;
use serde::{Deserialize, Serialize};

/// The fully resolved input to a Worker. Only the Worker encodes MaaCore connection extras.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connection {
    pub client_type: ClientType,
    pub controller: Controller,
}

/// The controller and all its parameters for this particular instance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum Controller {
    #[serde(rename = "ADB")]
    Adb(Adb),
    #[serde(rename = "ModAVD")]
    ModAvd {
        adb: AdbConnection,
        root: String,
    },
    MuMu {
        adb: AdbConnection,
        path: String,
        index: u16,
        touch_mode: MuMuTouchMode,
    },
    #[serde(rename = "LDPlayer")]
    LdPlayer {
        adb: AdbConnection,
        path: String,
        index: u16,
        /// PID of the player process, not the virtual machine.
        pid: NonZeroU32,
        touch_mode: AdbTouchMode,
    },
    PlayTools(PlayTools),
    MaaFw(MaaFw),
}

/// The endpoint shared by all controllers that use ADB.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdbConnection {
    pub adb_path: String,
    pub address: String,
    pub adb_lite: bool,
}

/// A standard ADB controller without emulator extensions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Adb {
    pub adb: AdbConnection,
    pub config: String,
    pub touch_mode: AdbTouchMode,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum AdbTouchMode {
    #[serde(rename = "ADB")]
    Adb,
    MiniTouch,
    #[default]
    MaaTouch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum MuMuTouchMode {
    #[serde(rename = "ADB")]
    Adb,
    MiniTouch,
    #[default]
    MaaTouch,
    /// Use `MuMu` for touch input as well as screenshots.
    MuMu,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayTools {
    pub address: String,
    pub screencap_mode: ScreencapMode,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ScreencapMode {
    #[default]
    Default,
    #[serde(rename = "BGR")]
    Bgr,
    #[serde(rename = "SCK")]
    Sck,
}

/// The name of the control unit also determines the required parameters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "control_unit", deny_unknown_fields)]
pub enum MaaFw {
    Linux {
        target_is_pc: bool,
        control: LinuxControl,
    },
    AndroidNative(AndroidNative),
}

/// Controller settings for an existing Linux display.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinuxControl {
    /// Absolute path of the compositor socket when using Wlr.
    pub wayland_display: Option<String>,
    pub screencap: LinuxScreencap,
    pub input: LinuxInput,
}

impl LinuxControl {
    /// Whether capture or input needs a Wayland compositor socket.
    pub fn uses_wlr(&self) -> bool {
        matches!(self.screencap, LinuxScreencap::Wlr {}) || matches!(self.input, LinuxInput::Wlr {})
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", deny_unknown_fields)]
pub enum LinuxScreencap {
    Wlr {},
    PipeWire { node_id: NonZeroU32 },
}

impl Default for LinuxScreencap {
    fn default() -> Self {
        Self::Wlr {}
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", deny_unknown_fields)]
pub enum LinuxInput {
    Wlr {},
    UInput {
        #[serde(default = "default_uinput_path")]
        device_path: String,
        #[serde(deserialize_with = "screen_value")]
        #[cfg_attr(feature = "schema", schemars(range(max = 2147483647)))]
        width: NonZeroU32,
        #[serde(deserialize_with = "screen_value")]
        #[cfg_attr(feature = "schema", schemars(range(max = 2147483647)))]
        height: NonZeroU32,
    },
    Libei {
        socket_path: String,
    },
}

impl Default for LinuxInput {
    fn default() -> Self {
        Self::Wlr {}
    }
}

fn default_uinput_path() -> String {
    "/dev/uinput".to_owned()
}

/// A native control unit running on Android.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AndroidNative {
    pub library_path: String,
    pub screen_resolution: ScreenResolution,
    #[serde(default, deserialize_with = "screen_value")]
    #[cfg_attr(feature = "schema", schemars(range(max = 2147483647)))]
    pub display_id: u32,
    #[serde(default)]
    pub force_stop: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ScreenResolution {
    #[serde(deserialize_with = "screen_value")]
    #[cfg_attr(feature = "schema", schemars(range(max = 2147483647)))]
    pub width: NonZeroU32,
    #[serde(deserialize_with = "screen_value")]
    #[cfg_attr(feature = "schema", schemars(range(max = 2147483647)))]
    pub height: NonZeroU32,
}

// The control units read dimensions and display IDs into signed C integers.
fn screen_value<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Copy + Into<u32>,
{
    let value = T::deserialize(deserializer)?;
    i32::try_from(value.into()).map_err(serde::de::Error::custom)?;
    Ok(value)
}
