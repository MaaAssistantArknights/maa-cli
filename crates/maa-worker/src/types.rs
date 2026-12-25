use std::path::PathBuf;

use maa_types::{ClientType, MessageKind, TaskType, TouchMode};
use serde::{Deserialize, Serialize};
use serde_json::value::{RawValue, to_raw_value};

/// Which MaaCore to use and what to load. MaaCore cannot undo any of it, so a change requires a new
/// worker.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreSpec {
    /// The MaaCore shared library.
    pub library: PathBuf,
    /// The device used for OCR. MaaCore chooses if it is `None`.
    pub ocr: Option<OcrDevice>,
    /// Directories that contain a `resource` directory, in loading order.
    pub resources: Vec<PathBuf>,
    /// Files to lock for reading until the process ends, so that nobody removes the library and
    /// the resources while they are in use. They must exist.
    ///
    /// The owner should hold a shared lock itself until the launch has finished. Otherwise they
    /// may be removed just before the worker locks them. An exclusive lock would keep the worker
    /// out.
    pub locks: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OcrDevice {
    Cpu,
    /// A GPU selector understood by MaaCore.
    Gpu(String),
}

/// How to connect to a device. A change only takes effect with the next
/// [`Worker::connect`](crate::Worker::connect).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connection {
    pub adb_path: String,
    pub address: String,
    /// The name of a connection configuration in the resources of MaaCore.
    pub config: String,
    pub client_type: ClientType,
    pub touch_mode: TouchMode,
    pub adb_lite: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub kind: TaskType,
    /// Passed to MaaCore as it is.
    pub params: Box<RawValue>,
}

impl Task {
    pub fn new(kind: TaskType, params: &impl Serialize) -> serde_json::Result<Self> {
        Ok(Self {
            kind,
            params: to_raw_value(params)?,
        })
    }
}

#[derive(Debug)]
pub enum Event {
    Message(CoreMessage),
    /// The task has ended. No message with its ID follows.
    Finished {
        /// False if MaaCore has reported the loss of the connection. True does not mean that the
        /// device was checked.
        connected: bool,
    },
}

/// A message of MaaCore.
///
/// If its `taskid` is missing or zero, it does not belong to the task and is only useful for
/// display. Otherwise it belongs to the running one. A [`ReportRequest`](MessageKind::ReportRequest) contains user IDs: do not log it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CoreMessage {
    pub kind: MessageKind,
    /// The JSON text of MaaCore, unchanged.
    pub details: Box<RawValue>,
}

/// A screenshot, scaled to [`WIDTH`](Self::WIDTH) × [`HEIGHT`](Self::HEIGHT) pixels.
#[derive(Clone, PartialEq, Eq)]
pub struct Frame(pub(crate) Vec<u8>);

impl Frame {
    pub const HEIGHT: i32 = 720;
    /// MaaCore only accepts screens with this aspect ratio.
    pub const WIDTH: i32 = 1280;

    pub fn png(&self) -> &[u8] {
        &self.0
    }

    pub fn into_png(self) -> Vec<u8> {
        self.0
    }
}

impl std::fmt::Debug for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Frame({} bytes)", self.0.len())
    }
}
