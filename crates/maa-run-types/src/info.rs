use std::sync::Arc;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::{Phase, RunStatus, TaskPosition};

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
    /// The name and version of the program that submitted the run.
    pub client: String,
    /// The time when the run was submitted.
    pub submitted_at: Timestamp,
    /// The reason why the run has not started, unless it only waits for a screenshot or a click.
    pub waiting: Option<Waiting>,
    /// The status of the tasks.
    pub status: Arc<RunStatus>,
}

/// The fields needed to list runs without transferring their results.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunSummary {
    pub id: RunId,
    pub name: String,
    pub device: String,
    pub submitted_at: Timestamp,
    pub waiting: Option<Waiting>,
    pub phase: Phase,
    pub task: Option<CurrentTask>,
}

/// The current task in the order of execution, including logins.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrentTask {
    /// The user-supplied name or the task type.
    pub name: String,
    /// One-based position across all sessions.
    pub index: usize,
    /// Number of tasks in all sessions.
    pub total: usize,
}

impl RunInfo {
    /// Returns the entry for this run in `run.list`.
    pub fn summary(&self) -> RunSummary {
        RunSummary {
            id: self.id,
            name: self.name.clone(),
            device: self.device.clone(),
            submitted_at: self.submitted_at,
            waiting: self.waiting,
            phase: self.status.phase,
            task: self.status.current_task(),
        }
    }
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
    /// The same typed event as in the local run.
    pub message: maa_callback::Event,
}
