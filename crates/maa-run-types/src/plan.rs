use maa_task_params::{ReportConfig, TaskContext, TaskParams};
use maa_types::TaskType;
use serde::{Deserialize, Serialize};

use crate::{DeviceSpec, Phase, RunStatus, SessionStatus, TaskDetail, TaskPosition, TaskStatus};

/// The complete `params` of a daemon's `run.submit` request.
///
/// ```
/// use maa_run_types::{DeviceSpec, RunPlan, Submission, WhenBusy};
///
/// fn params(device: DeviceSpec, plan: RunPlan) -> serde_json::Result<String> {
///     serde_json::to_string(&Submission {
///         name: "run daily".into(),
///         device,
///         plan,
///         when_busy: WhenBusy::Queue,
///         detached: false,
///     })
/// }
/// ```
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Submission {
    /// The name to display to clients, for example `run daily`.
    pub name: String,
    /// The device to use. All paths must be absolute, including the one of adb. Only the library
    /// can be a file name that the system searches for.
    pub device: DeviceSpec,
    /// The plan to execute.
    pub plan: RunPlan,
    /// What to do if the device is in use.
    pub when_busy: WhenBusy,
    /// Whether the run goes on without its client.
    pub detached: bool,
}

/// What to do with a run whose device is used by another run or program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhenBusy {
    /// The run waits until the device is available.
    Queue,
    /// The run is refused, because it depends on what the game shows right now.
    Fail,
}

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
    /// Where to report battle drops and recruitment results.
    #[serde(default, skip_serializing_if = "ReportConfig::is_empty")]
    pub report: ReportConfig,
    /// The sessions to execute in this order. A failed session does not prevent the next one.
    pub sessions: Vec<SessionPlan>,
    /// Whether to close the game at the end, unless the environment is stopped.
    pub close_game: bool,
    /// What to do with the environment.
    pub environment: EnvPlan,
    /// The settings of the run.
    pub behavior: Behavior,
}

impl RunStatus {
    /// Returns the initial status for following a plan without exposing its parameters.
    pub fn new(plan: &RunPlan) -> Self {
        let sessions = plan.sessions.iter().map(|session| {
            let login = session
                .login
                .iter()
                .map(|_| TaskStatus::new(None, TaskType::StartUp));
            let tasks = session.tasks.iter().map(|task| {
                let mut status = TaskStatus::new(task.name.clone(), task.params.kind());
                if let (TaskParams::Fight(params), TaskDetail::Fight(detail)) =
                    (&task.params, &mut status.detail)
                {
                    detail.target = params.times.map(|n| n.get().cast_unsigned());
                }
                status
            });
            SessionStatus {
                name: session.name.clone(),
                relogins: 0,
                tasks: login.chain(tasks).collect(),
            }
        });
        Self {
            phase: Phase::Waiting,
            sessions: sessions.collect(),
            errors: Vec::new(),
        }
    }
}

impl RunPlan {
    /// Combines this run's settings with the client selected for the device.
    pub fn task_context(&self, client_type: crate::ClientType) -> TaskContext<'_> {
        TaskContext {
            client_type,
            report: &self.report,
        }
    }

    /// Returns the positions of all tasks in order, including the logins.
    pub fn positions(&self) -> impl Iterator<Item = TaskPosition> {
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
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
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
/// Anything but the default requires a device with an [environment](crate::DeviceKind).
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
    use serde_json::{Map, from_value, json};

    use super::*;
    use crate::TaskState;

    fn task(kind: TaskType) -> TaskPlan {
        let params = match kind {
            TaskType::Copilot | TaskType::ParadoxCopilot => {
                Map::from_iter([("filename".into(), "plan.json".into())])
            }
            TaskType::SingleStep => Map::from_iter([
                ("type".into(), "copilot".into()),
                ("subtype".into(), "start".into()),
            ]),
            _ => Map::new(),
        };
        TaskPlan {
            name: Some(format!("my {kind}")),
            params: TaskParams::from_params(kind, params).unwrap(),
        }
    }

    /// Two sessions, of which only the first one logs in.
    #[test]
    fn initial_status() {
        let session = |name: &str, login, tasks: &[TaskType]| SessionPlan {
            name: Some(name.to_owned()),
            login,
            tasks: tasks.iter().copied().map(task).collect(),
        };
        let mut plan = RunPlan {
            report: ReportConfig::default(),
            sessions: vec![
                session(
                    "a",
                    Some(Login {
                        account: Some("secret".into()),
                    }),
                    &[TaskType::Fight, TaskType::Mall],
                ),
                session("b", None, &[TaskType::Fight]),
            ],
            close_game: false,
            environment: EnvPlan::default(),
            behavior: Behavior {
                auto_reconnect: AutoReconnect::Never,
                deployment_with_pause: false,
            },
        };
        plan.sessions[0].tasks[0].params = TaskParams::from_params(
            TaskType::Fight,
            Map::from_iter([("times".into(), 20.into())]),
        )
        .unwrap();
        let status = RunStatus::new(&plan);
        assert!(
            matches!(&status.sessions[0].tasks[1].detail, TaskDetail::Fight(detail) if detail.target == Some(20))
        );
        assert!(!json!(status).to_string().contains("secret"));
        assert_eq!(status.phase, Phase::Waiting);
        let names: Vec<_> = status
            .sessions
            .iter()
            .map(|session| {
                let tasks = session.tasks.iter().map(|task| task.name.as_deref());
                (session.name.as_deref(), tasks.collect::<Vec<_>>())
            })
            .collect();
        assert_eq!(names, [
            (Some("a"), vec![None, Some("my Fight"), Some("my Mall")]),
            (Some("b"), vec![Some("my Fight")]),
        ]);
        let mut tasks = status.sessions.iter().flat_map(|session| &session.tasks);
        assert!(tasks.all(|task| task.state == TaskState::Pending));
    }

    #[test]
    fn task_names_and_results_match_the_core_types() {
        for kind in TaskType::VARIANTS {
            let params = task(kind).params;
            let result = TaskDetail::new(kind);
            assert_eq!(params.kind(), kind);
            assert_eq!(result.kind(), kind);
            let name = kind.to_str();
            assert_eq!(json!(params)["type"], name);
            let detail = json!(result);
            assert!(detail == name || detail.get(name).is_some(), "{detail}");
        }
    }

    #[test]
    fn task_wire_format() {
        let raw = json!({
            "name": "daily", "type": "Fight",
            "params": { "times": 2, "DrGrandet": true },
        });
        let task: TaskPlan = from_value(raw.clone()).unwrap();
        assert_eq!(json!(task), raw);
        assert!(matches!(task.params, TaskParams::Fight(p) if p.times.map(|n| n.get()) == Some(2)));
        let mut bad = raw.clone();
        bad["times"] = json!(4);
        assert!(from_value::<TaskPlan>(bad).is_err());
        let mut bad = raw;
        bad["params"]["time"] = json!(1);
        assert!(from_value::<TaskPlan>(bad.clone()).is_err());
        bad["params"] = json!({"times": "2"});
        assert!(from_value::<TaskPlan>(bad).is_err());
    }
}
