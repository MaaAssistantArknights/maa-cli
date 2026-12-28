use std::path::PathBuf;

use maa_types::{ClientType, TouchMode};
use serde::{Deserialize, Serialize};

/// The device to control, and the MaaCore to control it with.
///
/// All values are final. Changing any of them requires opening the device again, unlike the
/// settings in a `RunPlan`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceSpec {
    /// The MaaCore library and resources to load.
    pub core: CoreSpec,
    /// The settings for connecting to the device.
    ///
    /// The address must be empty for Waydroid, MuMu and LDPlayer. The environment determines
    /// the address. [`Env::Avd`] needs `emulator-N`, where `N` is the even port of its console.
    ///
    /// With [`TouchMode::MacPlayTools`](maa_types::TouchMode::MacPlayTools), the device is a game
    /// of PlayCover, which is started as an app before the login.
    pub connection: Connection,
    /// The environment that a run can start and stop, or `None` if there is none.
    pub environment: Option<Env>,
}

/// An environment that the game runs in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Env {
    /// A Windows MuMu instance controlled by MuMuManager.exe.
    MuMu { manager: String, index: u16 },
    /// An LDPlayer instance controlled by ldconsole.exe.
    #[serde(rename = "LDPlayer")]
    LdPlayer { manager: String, index: u16 },
    /// A Waydroid session, which only exists on Linux.
    Waydroid,
    /// An Android Virtual Device at a fixed emulator console port.
    #[serde(rename = "AVD")]
    Avd {
        /// The name reported by `emulator -list-avds`.
        name: String,
        /// The path of the emulator executable.
        emulator: String,
        /// Additional arguments to start it with.
        args: Vec<String>,
    },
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

/// The settings for connecting to a device.
///
/// A change takes effect with the next connection attempt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connection {
    /// The path or name of the adb executable.
    pub adb_path: String,
    /// The address of the device, for example `127.0.0.1:5555`.
    pub address: String,
    /// The name of the connection configuration in the resources of MaaCore, for example
    /// `General`.
    pub config: String,
    /// Additional settings of MaaCore for `config`, which it keeps until the worker ends.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extras: Option<serde_json::Map<String, serde_json::Value>>,
    /// The client of the game that runs on the device.
    pub client_type: ClientType,
    /// The method that MaaCore uses to send touch input.
    pub touch_mode: TouchMode,
    /// Whether MaaCore uses its built-in adb client, which avoids starting the adb executable for
    /// every command.
    pub adb_lite: bool,
}
