use std::path::PathBuf;

use maa_types::{ClientType, MessageKind, TaskType, TouchMode};
use serde::{Deserialize, Serialize};
use serde_json::value::{RawValue, to_raw_value};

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
/// A change takes effect with the next [`Worker::connect`](crate::Worker::connect).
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

/// A task for MaaCore.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    /// The type of the task.
    pub kind: TaskType,
    /// The parameters as JSON, which are passed to MaaCore unchanged.
    pub params: Box<RawValue>,
}

impl Task {
    /// Creates a task with parameters that are serialized to JSON.
    ///
    /// # Errors
    ///
    /// Returns an error if the parameters cannot be represented as JSON.
    pub fn new(kind: TaskType, params: &impl Serialize) -> serde_json::Result<Self> {
        Ok(Self {
            kind,
            params: to_raw_value(params)?,
        })
    }
}

/// An event reported by a worker.
#[derive(Debug)]
pub enum Event {
    /// MaaCore sent a message.
    Message(CoreMessage),
    /// The running task has ended. No further message belongs to it.
    Finished {
        /// Whether the device is still connected as far as MaaCore knows.
        ///
        /// `false` means that MaaCore reported the loss of the connection. `true` does not
        /// guarantee that the device still responds.
        connected: bool,
    },
}

/// A message sent by MaaCore.
///
/// It belongs to the running task if it has a `taskid` other than zero. Any other message cannot be
/// attributed to a task.
///
/// A [`ReportRequest`](MessageKind::ReportRequest) contains user IDs and must not be logged.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CoreMessage {
    /// The type of the message.
    pub kind: MessageKind,
    /// The content of the message as the original JSON text.
    pub details: Box<RawValue>,
}

/// A screenshot encoded as PNG.
///
/// MaaCore scales every screenshot to [`WIDTH`](Self::WIDTH) × [`HEIGHT`](Self::HEIGHT) pixels and
/// only accepts devices with this aspect ratio.
#[derive(Clone, PartialEq, Eq)]
pub struct Frame(pub(crate) Vec<u8>);

impl Frame {
    /// The height of a screenshot in pixels.
    pub const HEIGHT: i32 = 720;
    /// The width of a screenshot in pixels.
    pub const WIDTH: i32 = 1280;

    /// Returns the screenshot as a buffer encoded as PNG.
    pub fn png(&self) -> &[u8] {
        &self.0
    }

    /// Converts the screenshot into a buffer encoded as PNG.
    ///
    /// This consumes the `Frame`, so the buffer is not copied.
    pub fn into_png(self) -> Vec<u8> {
        self.0
    }
}

impl std::fmt::Debug for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Frame({} bytes)", self.0.len())
    }
}
