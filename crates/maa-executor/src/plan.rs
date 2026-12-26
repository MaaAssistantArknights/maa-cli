use maa_types::{ClientType, TaskType};
use serde_json::{Map, Value};

use crate::TaskPosition;

/// The sessions to execute on a device, and what to do before and after them.
///
/// All values are final: nothing is read from the configuration or asked during a run.
///
/// Without any sessions, only the [`finish`](Self::finish) is executed. It succeeds if there is
/// nothing to close or stop.
#[derive(Clone, Debug, PartialEq)]
pub struct RunPlan {
    /// Whether to start the environment if it is not running. If `false`, the sessions fail
    /// instead.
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
    /// Returns the positions of all tasks in order, including the logins.
    pub(crate) fn positions(&self) -> impl Iterator<Item = TaskPosition> {
        let sessions = self.sessions.iter().enumerate();
        sessions.flat_map(|(session, plan)| {
            let count = usize::from(plan.login.is_some()) + plan.tasks.len();
            (0..count).map(move |task| TaskPosition { session, task })
        })
    }
}

/// A group of tasks that depend on the same login, usually those of one account.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionPlan {
    /// The name to display.
    pub name: Option<String>,
    /// The login before the tasks, which also starts the game. If it does not succeed, the tasks
    /// are skipped. If it is `None`, the tasks are executed in the game as it is.
    pub login: Option<Login>,
    /// The tasks to execute in this order. A failed task does not prevent the next one.
    pub tasks: Vec<TaskPlan>,
}

/// The login at the beginning of a session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Login {
    /// The account to switch to, or `None` to stay with the current one.
    pub account: Option<String>,
}

impl Login {
    /// Returns the task that starts the game of this client and logs in.
    pub(crate) fn task(&self, client_type: ClientType) -> TaskPlan {
        let mut params = Map::new();
        params.insert("start_game_enabled".to_owned(), true.into());
        params.insert("client_type".to_owned(), client_type.to_str().into());
        if let Some(account) = &self.account {
            params.insert("account_name".to_owned(), account.as_str().into());
        }
        TaskPlan {
            name: None,
            kind: TaskType::StartUp,
            params,
        }
    }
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
/// Logging in again repeats the login of the session, and then continues with the interrupted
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
