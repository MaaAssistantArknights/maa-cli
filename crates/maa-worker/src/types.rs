use std::collections::BTreeMap;

use maa_types::{TaskType, primitive::AsstTaskId};
use serde::{Deserialize, Serialize};
use serde_json::value::{RawValue, to_raw_value};

use crate::CoreEvent;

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
#[derive(Debug, Serialize, Deserialize)]
pub enum Event {
    /// A public observation, optionally attributed to the running task.
    Message {
        /// The verified task ID, or `None` for an unassigned message.
        task_id: Option<AsstTaskId>,
        /// The information that can be shared with observers.
        message: CoreEvent,
    },
    /// The running task has ended. No further message belongs to it.
    Finished {
        /// Whether the device is still connected as far as MaaCore knows.
        ///
        /// `false` means that MaaCore reported the loss of the connection. `true` does not
        /// guarantee that the device still responds.
        connected: bool,
    },
}

/// A private request for the owner's report sender. Its contents must never be logged.
#[derive(Serialize, Deserialize)]
pub struct ReportRequest {
    /// The statistics service.
    pub subtask: ReportTarget,
    /// The destination URL.
    pub url: String,
    /// Additional HTTP headers, which may include credentials.
    pub headers: BTreeMap<String, String>,
    /// The request body, which may contain user IDs.
    pub body: String,
}

/// The service for which MaaCore prepared a report.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum ReportTarget {
    #[serde(rename = "ReportToPenguinStats")]
    PenguinStats,
    #[serde(rename = "ReportToYituliu")]
    Yituliu,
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
