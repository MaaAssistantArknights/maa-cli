use std::path::{Path, PathBuf};

use maa_types::ClientType;
use serde::{Deserialize, Serialize};

use crate::{Adb, AdbConnection, AdbTouchMode, MuMuTouchMode, PlayTools};

/// A device and all settings known when its run is submitted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceSpec {
    pub core: CoreSpec,
    pub client_type: ClientType,
    pub device: DeviceKind,
}

/// A device determines which environment to manage and how to find its running instance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum DeviceKind {
    /// An unmanaged target, including the resolved `MuMuPro` and Androws presets.
    Generic(Adb),
    #[serde(rename = "AVD")]
    Avd {
        adb: AdbConnection,
        /// Absent when only connecting to an already running emulator.
        launch: Option<AvdLaunch>,
        controller: AvdController,
    },
    MuMu {
        instance: WindowsInstance,
        controller: MuMuController,
    },
    #[serde(rename = "LDPlayer")]
    LdPlayer {
        instance: WindowsInstance,
        controller: LdPlayerController,
    },
    Waydroid {
        adb_path: String,
        adb_lite: bool,
        config: String,
        touch_mode: AdbTouchMode,
    },
    PlayCover(PlayTools),
    Win32 {
        /// Absolute executable path for launch, or discover an existing Arknights.exe.
        path: Option<String>,
        window_name: Option<String>,
        controller: crate::Win32Methods,
    },
}

impl DeviceKind {
    /// Returns the program and directory paths used by the device.
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        let paths = match self {
            Self::Generic(adb) => [Some(&adb.adb.adb_path), None, None],
            Self::Avd {
                adb,
                launch,
                controller,
            } => [
                Some(&adb.adb_path),
                launch.as_ref().map(|launch| &launch.emulator),
                match controller {
                    AvdController::ModAvd { root } => root.as_ref(),
                    AvdController::Adb { .. } => None,
                },
            ],
            Self::MuMu { instance, .. } | Self::LdPlayer { instance, .. } => [
                Some(&instance.adb_path),
                Some(&instance.manager),
                Some(&instance.path),
            ],
            Self::Waydroid { adb_path, .. } => [Some(adb_path), None, None],
            Self::PlayCover(_) => [None; 3],
            Self::Win32 { path, .. } => [path.as_ref(), None, None],
        };
        paths.into_iter().flatten().map(Path::new)
    }
}

/// The settings for starting a named Android virtual device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AvdLaunch {
    pub name: String,
    pub emulator: String,
    pub args: Vec<String>,
}

/// The library is optional so that an unsuccessful download can fall back to ADB.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum AvdController {
    #[serde(rename = "ADB")]
    Adb { touch_mode: AdbTouchMode },
    #[serde(rename = "ModAVD")]
    ModAvd { root: Option<String> },
}

/// A local emulator instance.
///
/// After boot the executor queries the ADB address for `MuMu` or the player PID for `LDPlayer`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowsInstance {
    /// The emulator installation directory.
    pub path: String,
    pub index: u16,
    pub manager: String,
    pub adb_path: String,
    pub adb_lite: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum MuMuController {
    #[serde(rename = "ADB")]
    Adb {
        touch_mode: AdbTouchMode,
    },
    MuMu {
        touch_mode: MuMuTouchMode,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum LdPlayerController {
    #[serde(rename = "ADB")]
    Adb { touch_mode: AdbTouchMode },
    #[serde(rename = "LDPlayer")]
    LdPlayer { touch_mode: AdbTouchMode },
}

/// The MaaCore library and resources that a worker loads.
///
/// MaaCore cannot unload any of them, so a change requires a new worker.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreSpec {
    /// The path of the MaaCore shared library.
    pub library: PathBuf,
    /// The device that runs the OCR, or `None` to let MaaCore choose.
    pub ocr: Option<OcrDevice>,
    /// The directories to load resources from, in this order.
    ///
    /// Each of them contains a `resource` directory.
    pub resources: Vec<PathBuf>,
    /// The files on which the worker holds a shared lock until its process ends, so that the
    /// library and the resources are not removed while they are in use.
    ///
    /// The files must exist. The caller should hold a shared lock on them until the launch has
    /// finished, because they could otherwise be removed just before the worker locks them. An
    /// exclusive lock keeps the worker out.
    pub locks: Vec<PathBuf>,
}

/// A device that can run the OCR.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OcrDevice {
    /// The CPU.
    Cpu,
    /// The GPU with this selector, for example `0`. It is passed to MaaCore unchanged.
    Gpu(String),
}
