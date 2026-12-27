use maa_task_params::{StartUp, TaskParams};
use maa_types::ClientType;
use serde::{Deserialize, Serialize};

use crate::TaskPosition;

/// The sessions to execute on a device, and what to do before and after them.
///
/// All values are final: nothing is read from the configuration or asked during a run.
///
/// At the end, the environment is stopped or the game is closed, even if some sessions failed. This
/// is skipped if the run is cancelled, and succeeds if there is nothing to stop or close.
///
/// A plan without sessions can start or stop the environment, or close the game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunPlan {
    /// The sessions to execute in this order. A failed session does not prevent the next one.
    pub sessions: Vec<SessionPlan>,
    /// Whether to close the game at the end, unless the environment is stopped.
    pub close_game: bool,
    /// What to do with the environment.
    pub environment: EnvPlan,
    /// The settings of the run.
    pub behavior: Behavior,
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Login {
    /// The account to switch to, or `None` to stay with the current one.
    pub account: Option<String>,
}

impl Login {
    /// Returns the task that starts the game of this client and logs in.
    pub(crate) fn task(&self, client_type: ClientType) -> TaskPlan {
        TaskPlan {
            name: None,
            params: StartUp {
                start_game_enabled: Some(true),
                client_type: Some(client_type.to_str().to_owned()),
                account_name: self.account.clone(),
                ..Default::default()
            }
            .into(),
        }
    }
}

/// A task and its parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskPlan {
    /// The name to display.
    pub name: Option<String>,
    /// The task type and its parameters. Only an interrupted task can have its limits lowered.
    #[serde(flatten)]
    pub params: TaskParams,
}

/// The settings of a run, which can change without preparing the device again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Behavior {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoReconnect {
    /// The remaining tasks of the session are skipped.
    Never,
    /// The game logs in again, but only once per session.
    Once,
    /// The game logs in again every time.
    Always,
}

/// What to do with the environment of the device, for example a Waydroid session.
///
/// Anything but the default requires a device with an [environment](crate::DeviceSpec::environment).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvPlan {
    /// Whether to start it if it is not running. If `false`, the sessions fail instead.
    pub start: bool,
    /// Whether to stop it at the end, which also ends the game.
    pub stop: StopEnv,
}

/// Whether to stop the environment at the end of a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopEnv {
    /// It keeps running.
    #[default]
    Never,
    /// It is stopped if this run has started it.
    IfStarted,
    /// It is stopped, no matter who has started it.
    Always,
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::{from_value, json};

    use super::*;

    #[test]
    fn task_wire_format() {
        let raw = json!({
            "name": "daily", "type": "Fight",
            "params": { "times": 2, "DrGrandet": true, "future": {"count": 1} },
        });
        let task: TaskPlan = from_value(raw.clone()).unwrap();
        assert_eq!(json!(task), raw);
        assert!(matches!(task.params, TaskParams::Fight(p) if p.times == Some(2)));
        let mut bad = raw.clone();
        bad["times"] = json!(4);
        assert!(from_value::<TaskPlan>(bad).is_err());
        let mut bad = raw;
        bad["params"]["times"] = json!("2");
        assert!(from_value::<TaskPlan>(bad).is_err());
    }
}
