use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::{CoreEvent, RunStatus, TaskPosition};

/// The number of a run, starting at 1 for each daemon.
pub type RunId = u64;

/// A run and its progress, which is also its result once it has finished.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunInfo {
    /// The number of the run.
    pub id: RunId,
    /// The name to display, for example `run daily`.
    pub name: String,
    /// The name of the device, also used for its directory.
    pub device: String,
    /// Whether the run has ended. Nothing changes any more then.
    pub finished: bool,
    /// The name and version of the program that submitted the run.
    pub client: String,
    /// The time when the run was submitted.
    pub submitted_at: Timestamp,
    /// The reason why the run has not started, unless it only waits for a screenshot or a click.
    pub waiting: Option<Waiting>,
    /// The status of the tasks.
    pub status: RunStatus,
}

/// The reason why a run has not started yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Waiting {
    /// Other runs on the same device were submitted before.
    Runs,
    /// Another program uses the device.
    Program,
}

/// An observation for display. Subscribers can miss these and should use [`RunInfo`] for progress.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunMessage {
    /// The number of the run.
    pub id: RunId,
    /// The task that the message belongs to, or `None` if it does not belong to a particular one.
    pub at: Option<TaskPosition>,
    /// The message, which contains neither accounts nor user IDs.
    pub message: CoreEvent,
}
