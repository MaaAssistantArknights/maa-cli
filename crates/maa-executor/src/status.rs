use jiff::Timestamp;
use maa_types::{MessageKind, TaskType};
use maa_worker::CoreMessage;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{RunPlan, SessionPlan, TaskDetail};

/// The progress of a run, which is also its result once it has finished.
///
/// It is determined by the plan and the [`Event`]s alone, so applying the same events always
/// results in the same status.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunStatus {
    /// The current phase of the run.
    pub phase: Phase,
    /// The status of each session, in the order of the plan.
    pub sessions: Vec<SessionStatus>,
    /// The errors that do not belong to a task, such as a failed connection.
    pub errors: Vec<String>,
}

/// The status of a session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionStatus {
    /// The name from the plan.
    pub name: Option<String>,
    /// The status of each task, starting with the login if there is one.
    pub tasks: Vec<TaskStatus>,
}

/// The status of a task.
///
/// It does not include the parameters, because they can contain accounts and user IDs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TaskStatus {
    /// The name from the plan.
    pub name: Option<String>,
    /// The type of the task.
    #[serde(rename = "type")]
    pub kind: TaskType,
    /// The current state of the task.
    pub state: TaskState,
    /// The last error reported by MaaCore that the task has not recovered from.
    pub error: Option<String>,
    /// The time when the task started for the first time, or `None` if it has not started.
    pub started_at: Option<Timestamp>,
    /// The time when the task ended, or `None` if it has not started or not ended.
    pub ended_at: Option<Timestamp>,
    /// The results collected so far, or `None` if this type of task does not report any.
    pub detail: Option<TaskDetail>,
}

/// A phase of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// The run has not begun yet.
    Waiting,
    /// The plan is checked, the environment started and the device connected.
    Preparing,
    /// The sessions are executed.
    Running,
    /// The game is closed or the environment stopped.
    Finishing,
    /// The run has ended with this outcome.
    Finished(Outcome),
}

/// The outcome of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// All tasks have succeeded, and no other error has occurred.
    Succeeded,
    /// A task has not succeeded, or another error has occurred.
    Failed,
    /// The run was cancelled before it could succeed.
    Cancelled,
}

/// The state of a task.
///
/// All states except [`Pending`](Self::Pending) and [`Running`](Self::Running) are final.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    /// The task has not started yet.
    Pending,
    /// The task is running, or continues as soon as the game has logged in again.
    Running,
    /// MaaCore has completed the task, or the task had already reached a limit when the game went
    /// offline.
    Succeeded,
    /// MaaCore has reported an error, or the task was not continued after the game went offline.
    Failed,
    /// The task was stopped before it was complete.
    Stopped,
    /// The task was never started.
    Skipped,
    /// The result is unknown, for example because MaaCore crashed. Even whether the task was
    /// started can be unknown.
    Unknown,
}

impl TaskState {
    /// Returns the state of a task after MaaCore has sent this message about it, or `None` if it
    /// stays the same.
    pub(crate) fn after(message: MessageKind) -> Option<Self> {
        match message {
            MessageKind::TaskChainStart => Some(Self::Running),
            MessageKind::TaskChainCompleted => Some(Self::Succeeded),
            MessageKind::TaskChainError => Some(Self::Failed),
            MessageKind::TaskChainStopped => Some(Self::Stopped),
            _ => None,
        }
    }

    pub(crate) fn is_final(self) -> bool {
        !matches!(self, Self::Pending | Self::Running)
    }
}

/// The position of a task in a [`RunPlan`] and its [`RunStatus`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPosition {
    /// The index of the session.
    pub session: usize,
    /// The index of the task in the session. The login is the first task if there is one.
    pub task: usize,
}

/// An event of a run.
#[derive(Clone, Debug)]
pub enum Event {
    /// The run has entered this phase.
    Phase(Phase),
    /// A task has entered another state.
    Task {
        at: TaskPosition,
        state: TaskState,
        time: Timestamp,
    },
    /// MaaCore sent a message. It is only useful for display if it does not belong to a task.
    Message {
        at: Option<TaskPosition>,
        message: CoreMessage,
    },
    /// An error has occurred that does not belong to a task.
    Error(String),
}

impl RunStatus {
    /// Creates the status of a run that has not begun yet.
    pub fn new(plan: &RunPlan) -> Self {
        Self {
            phase: Phase::Waiting,
            sessions: plan.sessions.iter().map(SessionStatus::new).collect(),
            errors: Vec::new(),
        }
    }

    /// Updates the status with the next event of the run.
    ///
    /// # Panics
    ///
    /// Panics if the event is about a task that is not part of the plan.
    pub fn apply(&mut self, event: &Event) {
        match event {
            Event::Phase(phase) => self.phase = *phase,
            Event::Task { at, state, time } => self.task_mut(*at).set_state(*state, *time),
            Event::Message { at, message } => {
                let Some(at) = at else { return };
                let task = self.task_mut(*at);
                match message.kind {
                    MessageKind::SubTaskStart => task.error = None,
                    MessageKind::SubTaskError if !task.state.is_final() => {
                        task.record_error(message.details.get());
                    }
                    _ => {}
                }
                if let Some(detail) = &mut task.detail {
                    detail.update(message);
                }
            }
            Event::Error(error) => self.errors.push(error.clone()),
        }
    }

    fn task_mut(&mut self, at: TaskPosition) -> &mut TaskStatus {
        &mut self.sessions[at.session].tasks[at.task]
    }
}

impl SessionStatus {
    fn new(plan: &SessionPlan) -> Self {
        let login = plan.login.iter();
        let login = login.map(|_| TaskStatus::new(None, TaskType::StartUp));
        let tasks = plan.tasks.iter();
        let tasks = tasks.map(|task| TaskStatus::new(task.name.clone(), task.kind));
        Self {
            name: plan.name.clone(),
            tasks: login.chain(tasks).collect(),
        }
    }
}

impl TaskStatus {
    fn new(name: Option<String>, kind: TaskType) -> Self {
        Self {
            name,
            kind,
            state: TaskState::Pending,
            error: None,
            started_at: None,
            ended_at: None,
            detail: TaskDetail::new(kind),
        }
    }

    /// Returns the name from the plan or the task type if the task has no name.
    pub fn display_name(&self) -> &str {
        self.name.as_deref().unwrap_or(self.kind.to_str())
    }

    fn record_error(&mut self, raw: &str) {
        let message: Value = serde_json::from_str(raw).unwrap_or_default();
        let text = |key: &str| message[key].as_str().filter(|s| !s.is_empty());
        let subtask = text("subtask");
        if let Some(why) = text("why") {
            self.error = Some(match subtask {
                Some(name) => format!("{name}: {why}"),
                None => why.to_owned(),
            });
            return;
        }
        if let Some(first) = message["first"].as_array() {
            let steps: Vec<_> = first
                .iter()
                .filter_map(Value::as_str)
                .filter(|s| !s.is_empty())
                .collect();
            if !steps.is_empty() {
                self.error = Some(format!("Stuck at {}", steps.join(", ")));
                return;
            }
        }
        if self.error.is_none() {
            self.error = subtask.map(|name| format!("{name} failed"));
        }
    }

    fn set_state(&mut self, state: TaskState, time: Timestamp) {
        if state != TaskState::Failed {
            self.error = None;
        }
        if state == TaskState::Running {
            self.started_at.get_or_insert(time);
        } else if self.state == TaskState::Running {
            self.ended_at = Some(time);
        }
        self.state = state;
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::{Map, json, value::to_raw_value};

    use super::*;
    use crate::{AutoReconnect, Behavior, EnvPlan, Login, TaskPlan};

    fn task(kind: TaskType) -> TaskPlan {
        TaskPlan {
            name: Some(format!("my {kind}")),
            kind,
            params: Map::new(),
        }
    }

    /// Two sessions, of which only the first one logs in.
    fn status() -> RunStatus {
        let session = |name: &str, login, tasks: &[TaskType]| SessionPlan {
            name: Some(name.to_owned()),
            login,
            tasks: tasks.iter().copied().map(task).collect(),
        };
        RunStatus::new(&RunPlan {
            sessions: vec![
                session("a", Some(Login { account: None }), &[
                    TaskType::Fight,
                    TaskType::Mall,
                ]),
                session("b", None, &[TaskType::Fight]),
            ],
            close_game: false,
            environment: EnvPlan::default(),
            behavior: Behavior {
                auto_reconnect: AutoReconnect::Never,
                deployment_with_pause: false,
            },
        })
    }

    const fn at(session: usize, task: usize) -> TaskPosition {
        TaskPosition { session, task }
    }

    fn time(second: i64) -> Timestamp {
        Timestamp::from_second(second).unwrap()
    }

    #[test]
    fn follow_the_plan() {
        let status = status();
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
    fn track_time_of_started_tasks() {
        let mut status = status();
        for (task, state, second) in [
            (0, TaskState::Running, 1),
            (0, TaskState::Succeeded, 2),
            (1, TaskState::Running, 3),
            // Started again.
            (1, TaskState::Running, 4),
            (2, TaskState::Skipped, 5),
        ] {
            status.apply(&Event::Task {
                at: at(0, task),
                state,
                time: time(second),
            });
        }
        let tasks: Vec<_> = status.sessions[0]
            .tasks
            .iter()
            .map(|task| (task.state, task.started_at, task.ended_at))
            .collect();
        assert_eq!(tasks, [
            (TaskState::Succeeded, Some(time(1)), Some(time(2))),
            (TaskState::Running, Some(time(3)), None),
            (TaskState::Skipped, None, None),
        ]);
    }

    #[test]
    fn collect_details_per_task() {
        let mut status = status();
        let drops = |at, stage| Event::Message {
            at,
            message: CoreMessage {
                kind: MessageKind::SubTaskExtraInfo,
                details: to_raw_value(&json!({
                    "what": "StageDrops",
                    "details": { "stage": { "stageCode": stage }, "drops": [] },
                }))
                .unwrap(),
            },
        };
        for event in [
            drops(Some(at(0, 1)), "1-7"),
            drops(Some(at(1, 0)), "CE-6"),
            drops(Some(at(0, 1)), "1-7"),
            // Neither of them has a detail to update.
            drops(Some(at(0, 2)), "SK-5"),
            drops(None, "SK-5"),
        ] {
            status.apply(&event);
        }

        let detail = |at: TaskPosition| {
            let detail = &status.sessions[at.session].tasks[at.task].detail;
            detail.as_ref().map(ToString::to_string)
        };
        assert_eq!(
            detail(at(0, 1)).unwrap(),
            "Fight 1-7, drops:\n1.\n2.\ntotal drops:\n"
        );
        assert_eq!(
            detail(at(1, 0)).unwrap(),
            "Fight CE-6, drops:\n1.\ntotal drops:\n"
        );
        assert_eq!(detail(at(0, 0)), None);
        assert_eq!(detail(at(0, 2)), None);
    }

    #[test]
    fn subtask_errors() -> serde_json::Result<()> {
        use MessageKind::{SubTaskError, SubTaskStart};

        let mut status = status();
        let at = at(0, 0);
        let state = |state| Event::Task {
            at,
            state,
            time: time(1),
        };
        let message = |kind, details: Value| -> serde_json::Result<Event> {
            Ok(Event::Message {
                at: Some(at),
                message: CoreMessage {
                    kind,
                    details: to_raw_value(&details)?,
                },
            })
        };
        let error = |details| message(SubTaskError, details);
        let inner = error(json!({"subtask":"Inner","why":"","first":[]}))?;
        let timeout = error(json!({"subtask":"Inner","first":["A"],"why":"timeout"}))?;
        let steps = Some("Stuck at A, B");
        for (event, expected) in [
            (state(TaskState::Running), None),
            (inner.clone(), Some("Inner failed")),
            (error(json!({"first":["A","B"]}))?, steps),
            (error(json!({"subtask":"Outer"}))?, steps),
            (message(SubTaskStart, json!({}))?, None),
            (timeout, Some("Inner: timeout")),
        ] {
            status.apply(&event);
            assert_eq!(status.task_mut(at).error.as_deref(), expected);
        }
        let mut recovered = status.clone();
        recovered.apply(&state(TaskState::Succeeded));
        assert!(recovered.task_mut(at).error.is_none());
        // Logging in again uses the position of the original login.
        recovered.apply(&inner);
        assert!(recovered.task_mut(at).error.is_none());
        status.apply(&state(TaskState::Failed));
        assert_eq!(status.task_mut(at).error.as_deref(), Some("Inner: timeout"));
        Ok(())
    }

    #[test]
    fn keep_errors_and_outcome() {
        let mut status = status();
        for event in [
            Event::Phase(Phase::Preparing),
            Event::Error("no device".to_owned()),
            Event::Phase(Phase::Finished(Outcome::Failed)),
        ] {
            status.apply(&event);
        }
        assert_eq!(status.phase, Phase::Finished(Outcome::Failed));
        assert_eq!(status.errors, ["no device"]);
    }
}
