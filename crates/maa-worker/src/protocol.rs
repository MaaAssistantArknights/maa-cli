//! Messages exchanged with the worker process, one JSON document per line.
//!
//! The client sends a [`Request`] and waits for its [`Message::Reply`] before sending the next
//! one, so replies need no ids. Callbacks can arrive at any time in between.

use std::path::PathBuf;

use maa_types::{ClientType, MessageKind, TaskType, TouchMode};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::CallError;

/// Increase when a message changes in a way the other side cannot understand.
pub(crate) const PROTOCOL_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
pub(crate) enum Request {
    Load(CoreSpec),
    /// Load only the library and return its version.
    Version(PathBuf),
    LockDevice(PathBuf),
    CreateInstance(InstanceOptions),
    AppendTask {
        task_type: TaskType,
        params: Value,
    },
    Connect(Connection),
    Connected,
    Start,
    Running,
    Stop,
    Screencap,
    Click {
        x: i32,
        y: i32,
    },
    /// The reply is a base64 string, or null if there is no image.
    Image,
    Shutdown,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Message {
    Hello { protocol: u32 },
    Reply(Result<Value, CallError>),
    Callback(Callback),
}

/// Process-wide settings of MaaCore.
///
/// MaaCore cannot undo any of these, so changing them requires a new worker.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreSpec {
    /// The MaaCore shared library.
    pub library: PathBuf,
    /// The directory where MaaCore writes its logs and caches.
    pub user_dir: PathBuf,
    /// The device used for OCR. MaaCore chooses if it is `None`.
    pub ocr: Option<OcrDevice>,
    /// Directories that contain a `resource` directory, in loading order.
    pub resources: Vec<PathBuf>,
    /// Files to lock for reading as long as the worker lives, so that nobody replaces the library
    /// and the resources while they are in use.
    ///
    /// Whoever replaces them must hold an exclusive lock on the same files meanwhile, otherwise
    /// the change goes unnoticed. A missing file is created, because an update could start at any
    /// time. Its directory must exist.
    #[serde(default)]
    pub locks: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OcrDevice {
    Cpu,
    /// A GPU selector understood by MaaCore.
    Gpu(String),
}

/// Options of a MaaCore instance. `None` keeps the default of MaaCore.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstanceOptions {
    pub touch_mode: Option<TouchMode>,
    pub deployment_with_pause: Option<bool>,
    pub adb_lite_enabled: Option<bool>,
    pub kill_adb_on_exit: Option<bool>,
    pub client_type: Option<ClientType>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connection {
    pub adb_path: String,
    pub address: String,
    pub config: String,
}

/// A message reported by MaaCore.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Callback {
    pub kind: MessageKind,
    pub details: Value,
}
