use maa_types::TaskType;
use serde_json::{Map, Value};

use crate::TaskPosition;

/// The sessions to execute on a device, and what to do before and after them.
///
/// All values are final: nothing is read from the configuration or asked during a run.
#[derive(Clone, Debug, PartialEq)]
pub struct RunPlan {
    /// Whether to start the environment if it is not running. If `false`, the run fails instead.
    pub start_env: bool,
    /// The sessions to execute in this order. A failed session does not prevent the next one.
    pub sessions: Vec<SessionPlan>,
    /// The action after the last session, even if some of them failed. It is skipped if the run is
    /// cancelled.
    pub finish: Finish,
    /// The settings of the run.
    pub options: RunOptions,
}

impl RunPlan {
    /// Returns all tasks in order, including the setups.
    pub(crate) fn tasks(&self) -> impl Iterator<Item = (TaskPosition, &TaskPlan)> {
        let sessions = self.sessions.iter().enumerate();
        sessions.flat_map(|(session, tasks)| {
            let tasks = tasks.setup.iter().chain(&tasks.tasks).enumerate();
            tasks.map(move |(task, plan)| (TaskPosition { session, task }, plan))
        })
    }
}

/// A group of tasks that depend on the same login, usually those of one account.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionPlan {
    /// The name to display.
    pub name: Option<String>,
    /// The task that logs in to the game, usually a `StartUp`. If it does not succeed, the other
    /// tasks are skipped.
    pub setup: Option<TaskPlan>,
    /// The tasks to execute in this order. A failed task does not prevent the next one.
    pub tasks: Vec<TaskPlan>,
}

/// A task and its parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct TaskPlan {
    /// The name to display.
    pub name: Option<String>,
    /// The type of the task.
    pub kind: TaskType,
    /// The parameters, which are passed to MaaCore unchanged unless the task is continued after
    /// the game has gone offline.
    pub params: Map<String, Value>,
}

/// The settings of a run, which can change without preparing the device again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunOptions {
    /// The reaction to the game going offline.
    pub auto_reconnect: AutoReconnect,
    /// Whether to pause the battle while deploying operators.
    pub deployment_with_pause: bool,
}

/// The reaction to the game going offline.
///
/// Logging in again executes the setup of the session, and then continues with the interrupted
/// task. The reason for going offline is unknown: if someone else has logged in to the same
/// account, logging in again ends their session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoReconnect {
    /// The remaining tasks of the session are skipped.
    Never,
    /// The game logs in again, but only once per session.
    Once,
    /// The game logs in again every time.
    Always,
}

/// The action at the end of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    /// The game and the environment are left as they are.
    KeepRunning,
    /// The game is closed, but the environment keeps running.
    CloseGame,
    /// The environment is stopped, which also ends the game.
    StopEnv,
    /// The environment is stopped if this run has started it. Otherwise, only the game is closed.
    StopEnvIfStarted,
}
