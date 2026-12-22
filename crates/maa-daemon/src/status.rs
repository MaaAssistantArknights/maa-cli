use jiff::Timestamp;
use maa_types::MessageKind;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::TaskDetail;

/// The current state of a run, which is also its result once it has finished.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunStatus {
    /// The number of the last event that is already included.
    pub seq: u64,
    pub state: RunState,
    /// Matches the sessions of the plan by index.
    pub sessions: Vec<SessionStatus>,
    /// Closing the game or stopping the environment. `None` if the plan keeps both running.
    pub finish: Option<TaskStatus>,
    /// Errors that do not belong to a task, such as a failed connection.
    pub errors: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunState {
    Queued,
    /// Starting the environment and connecting to the device.
    Preparing,
    Running,
    /// Closing the game or stopping the environment.
    Finishing,
    Finished(Outcome),
}

impl RunState {
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Finished(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Succeeded,
    Failed,
    Cancelled,
    /// At least one task may or may not have been executed.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionStatus {
    pub setup: Option<TaskStatus>,
    pub tasks: Vec<TaskStatus>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TaskStatus {
    pub state: TaskState,
    pub started_at: Option<Timestamp>,
    pub ended_at: Option<Timestamp>,
    /// What the task has done, if MaaCore reports it for this type of task.
    pub detail: Option<TaskDetail>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskState {
    #[default]
    Pending,
    Running,
    Succeeded,
    Failed,
    Stopped,
    /// The task was never started.
    Skipped,
    /// The task may have been started, but MaaCore did not report how it ended.
    Unknown,
}

impl TaskState {
    pub fn is_final(self) -> bool {
        !matches!(self, Self::Pending | Self::Running)
    }
}

/// Where a task is in the plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskPosition {
    Setup { session: usize },
    Task { session: usize, index: usize },
    Finish,
}

impl TaskPosition {
    pub fn session(self) -> Option<usize> {
        match self {
            Self::Setup { session } | Self::Task { session, .. } => Some(session),
            Self::Finish => None,
        }
    }
}

/// A change of a run.
///
/// Applying the events after [`RunStatus::seq`] in order keeps a status up to date. No event
/// requires a subscriber to interpret the callbacks of MaaCore for that.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub seq: u64,
    pub time: Timestamp,
    pub body: EventBody,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum EventBody {
    Run(RunState),
    /// The [`Event::time`] is when the task was started if it is running now, and when it ended if
    /// it was running before.
    Task {
        position: TaskPosition,
        state: TaskState,
    },
    /// Replaces the detail of the task. It follows the callback that caused the change.
    Detail {
        position: TaskPosition,
        detail: TaskDetail,
    },
    Error(String),
    /// A callback of MaaCore, forwarded unchanged for display. It does not change the status
    /// itself.
    Core {
        /// `None` if MaaCore does not tell which task it belongs to.
        position: Option<TaskPosition>,
        kind: MessageKind,
        details: Value,
    },
}
