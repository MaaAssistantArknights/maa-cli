use std::sync::Arc;

use jiff::Timestamp;
use maa_types::TaskType;
use serde::{Deserialize, Serialize};

use crate::{CurrentTask, TaskDetail};

/// The progress of a run, which is also its result once it has finished.
///
/// It is determined by the plan and the [`RunEvent`]s alone, so applying the same events always
/// results in the same status.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunStatus {
    /// The current phase of the run.
    pub phase: Phase,
    /// The status of each session, in the order of the plan.
    pub sessions: Vec<SessionStatus>,
    /// Failures that affect the outcome, in the order they occurred.
    pub errors: Vec<RunError>,
}

/// The status of a session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionStatus {
    /// The name from the plan.
    pub name: Option<String>,
    /// Successful logins after the game went offline, excluding the initial login.
    pub relogins: u32,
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
    /// The current state of the task.
    pub state: TaskState,
    /// The time when the task started for the first time, or `None` if it has not started.
    pub started_at: Option<Timestamp>,
    /// The time when the task ended, or `None` if it has not started or not ended.
    pub ended_at: Option<Timestamp>,
    /// The type of the task and its results so far.
    pub detail: TaskDetail,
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

impl Phase {
    /// Returns whether the run has reached its final outcome.
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Finished(_))
    }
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
    /// Returns whether the task has reached a final state.
    pub fn is_final(self) -> bool {
        !matches!(self, Self::Pending | Self::Running)
    }
}

/// The position of a task in a plan and its [`RunStatus`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPosition {
    /// The index of the session.
    pub session: usize,
    /// The index of the task in the session. The login is the first task if there is one.
    pub task: usize,
}

/// A failure recorded by the executor or daemon.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunError {
    /// The affected task, if the failure can be attributed to one.
    pub at: Option<TaskPosition>,
    /// When the failure was observed.
    pub time: Timestamp,
    /// A diagnostic for the user.
    pub message: String,
}

impl RunError {
    /// Records the time at the source so replaying an event preserves it.
    pub fn new(at: Option<TaskPosition>, message: impl Into<String>) -> Self {
        Self {
            at,
            time: Timestamp::now(),
            message: message.into(),
        }
    }
}

/// An event of a run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunEvent {
    /// The run has entered this phase.
    Phase(Phase),
    /// The game went offline and the account has logged in again.
    LoggedInAgain { session: usize },
    /// A task has entered another state.
    Task {
        at: TaskPosition,
        state: TaskState,
        time: Timestamp,
    },
    /// MaaCore sent a message. It is only useful for display if it does not belong to a task.
    Message {
        at: Option<TaskPosition>,
        message: maa_callback::Event,
    },
    /// A failure that affects the outcome.
    Error(RunError),
}

impl RunStatus {
    pub(crate) fn current_task(&self) -> Option<CurrentTask> {
        if self.phase != Phase::Running {
            return None;
        }
        let tasks = self.sessions.iter().flat_map(|session| &session.tasks);
        let total = tasks.clone().count();
        let (index, task) = tasks
            .enumerate()
            .find(|(_, task)| task.state == TaskState::Running)?;
        Some(CurrentTask {
            name: task.display_name().to_owned(),
            index: index + 1,
            total,
        })
    }

    /// Updates the status with the next event of the run.
    ///
    /// # Panics
    ///
    /// Panics if the event is about a task that is not part of the plan.
    pub fn apply(&mut self, event: &RunEvent) {
        match event {
            RunEvent::Phase(phase) => self.phase = *phase,
            RunEvent::LoggedInAgain { session } => self.sessions[*session].relogins += 1,
            RunEvent::Task { at, state, time } => self.task_mut(*at).set_state(*state, *time),
            RunEvent::Message { at, message } => {
                if let Some(at) = at {
                    self.task_mut(*at).detail.update(message);
                }
            }
            RunEvent::Error(error) => self.errors.push(error.clone()),
        }
    }

    /// Applies the event to a shared snapshot. Returns false for display-only messages,
    /// which leave the snapshot untouched even if another reader holds it.
    pub fn apply_shared(status: &mut Arc<Self>, event: &RunEvent) -> bool {
        if let RunEvent::Message { at, message } = event {
            let Some(at) = *at else { return false };
            let kind = status.sessions[at.session].tasks[at.task].detail.kind();
            return TaskDetail::update_with(message, |expected| {
                (kind == expected).then(|| &mut Arc::make_mut(status).task_mut(at).detail)
            });
        }
        Arc::make_mut(status).apply(event);
        true
    }

    /// Ends a run that was cancelled before it started or lost its executor.
    pub fn abandon(&mut self, outcome: Outcome, error: Option<RunError>) {
        let time = Timestamp::now();
        for task in self.sessions.iter_mut().flat_map(|s| &mut s.tasks) {
            match task.state {
                TaskState::Pending => task.set_state(TaskState::Skipped, time),
                TaskState::Running => task.set_state(TaskState::Unknown, time),
                _ => {}
            }
        }
        self.errors.extend(error);
        self.phase = Phase::Finished(outcome);
    }

    fn task_mut(&mut self, at: TaskPosition) -> &mut TaskStatus {
        &mut self.sessions[at.session].tasks[at.task]
    }
}

impl TaskStatus {
    /// Creates a pending task with empty results for its type.
    pub fn new(name: Option<String>, kind: TaskType) -> Self {
        Self {
            name,
            state: TaskState::Pending,
            started_at: None,
            ended_at: None,
            detail: TaskDetail::new(kind),
        }
    }

    /// Returns the configured name, falling back to the task type.
    pub fn display_name(&self) -> &str {
        self.name
            .as_deref()
            .unwrap_or_else(|| self.detail.kind().to_str())
    }

    fn set_state(&mut self, state: TaskState, time: Timestamp) {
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
    use maa_callback::{Event, EventKind, ExtraInfo, MessageKind};

    use super::*;

    fn status() -> RunStatus {
        let session = |kinds: &[TaskType]| SessionStatus {
            name: None,
            relogins: 0,
            tasks: kinds
                .iter()
                .map(|&kind| TaskStatus::new(None, kind))
                .collect(),
        };
        RunStatus {
            phase: Phase::Waiting,
            sessions: vec![
                session(&[TaskType::StartUp, TaskType::Fight, TaskType::Mall]),
                session(&[TaskType::Fight]),
            ],
            errors: Vec::new(),
        }
    }

    const fn at(session: usize, task: usize) -> TaskPosition {
        TaskPosition { session, task }
    }

    fn time(second: i64) -> Timestamp {
        Timestamp::from_second(second).unwrap()
    }

    #[test]
    fn current_task_counts_logins_and_previous_sessions() {
        let mut status = status();
        status.phase = Phase::Running;
        assert_eq!(status.current_task(), None);
        status.task_mut(at(1, 0)).state = TaskState::Running;
        assert_eq!(
            status.current_task(),
            Some(CurrentTask {
                name: "Fight".into(),
                index: 4,
                total: 4,
            })
        );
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
            status.apply(&RunEvent::Task {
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
        let first = at(0, 1);
        let second = at(1, 0);
        let mall = at(0, 2);
        for (at, count) in [
            (Some(first), 1),
            (Some(second), 3),
            (Some(first), 1),
            (Some(mall), 4),
            (None, 5),
        ] {
            let info = ExtraInfo::UseMedicine {
                count,
                is_expiring: false,
                medicines: vec![],
            };
            status.apply(&RunEvent::Message {
                at,
                message: Event::new(EventKind::SubTaskExtraInfo(info)),
            });
        }

        let detail = |at: TaskPosition| &status.sessions[at.session].tasks[at.task].detail;
        for (task, expected) in [(first, 2), (second, 3)] {
            let TaskDetail::Fight(fight) = detail(task) else {
                panic!("missing fight detail at {task:?}");
            };
            assert_eq!(fight.medicine, expected);
        }
        assert_eq!(detail(at(0, 0)), &TaskDetail::StartUp);
        assert_eq!(detail(mall), &TaskDetail::Mall);
    }

    #[test]
    fn message_round_trip() {
        let event = RunEvent::Message {
            at: Some(at(0, 1)),
            message: Event::new(EventKind::Unknown {
                kind: MessageKind::Unknown(43210),
                what: None,
            }),
        };
        let wire = serde_json::to_vec(&event).unwrap();
        assert_eq!(event, serde_json::from_slice(&wire).unwrap());
    }

    #[test]
    fn keep_errors_and_outcome() {
        let mut status = status();
        let error = RunError::new(None, "no device");
        for event in [
            RunEvent::Phase(Phase::Preparing),
            RunEvent::Error(error.clone()),
            RunEvent::Phase(Phase::Finished(Outcome::Failed)),
        ] {
            status.apply(&event);
        }
        assert_eq!(status.phase, Phase::Finished(Outcome::Failed));
        assert_eq!(status.errors, [error]);
    }
}
