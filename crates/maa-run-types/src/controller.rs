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
    Win32 {
        hwnd: std::num::NonZeroUsize,
        pid: NonZeroU32,
        methods: Win32Methods,
    },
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct Win32Methods {
    pub screencap_method: Win32Screencap,
    pub mouse_method: Win32Mouse,
    pub keyboard_method: Win32Keyboard,
}

// Values from MaaCore's AsstCaller.h. The wire format uses names, not flags.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[repr(u64)]
pub enum Win32Screencap {
    #[serde(rename = "GDI")]
    Gdi = 1,
    #[default]
    FramePool = 2,
    #[serde(rename = "DXGI_DesktopDup_Window")]
    DxgiWindow = 8,
    PrintWindow = 16,
    ScreenDC = 32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[repr(u64)]
pub enum Win32Mouse {
    Seize = 1,
    SendMessage = 2,
    PostMessage = 4,
    PostMessageWithCursorPos = 64,
    #[default]
    PostMessageWithWindowPos = 256,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[repr(u64)]
pub enum Win32Keyboard {
    Seize = 1,
    #[default]
    SendMessage = 2,
    PostMessage = 4,
}
