use std::collections::HashMap;

use jiff::Timestamp;
use maa_types::{MessageKind, primitive::AsstTaskId};
use serde_json::Value;

use crate::{
    Event, EventBody, Finish, Outcome, RunPlan, RunState, RunStatus, SessionStatus, TaskDetail,
    TaskPosition, TaskState, TaskStatus,
};

/// Follows the state of one run.
///
/// MaaCore executes the tasks in rounds: some tasks are added, started, and then all of them end.
/// For each round, [`add_task`](Self::add_task) every task before starting them, pass the callbacks
/// to [`handle_callback`](Self::handle_callback), and call [`end_round`](Self::end_round) when
/// MaaCore no longer runs and [`round_ended`](Self::round_ended) is true. MaaCore delivers its
/// callbacks asynchronously, so it may stop running before the last ones arrive.
pub struct RunTracker {
    status: RunStatus,
    /// MaaCore never reuses an ID within an instance, so callbacks of earlier runs are not found.
    positions: HashMap<AsstTaskId, TaskPosition>,
    round: Vec<TaskPosition>,
    round_ended: bool,
}

impl RunTracker {
    pub fn new(plan: &RunPlan) -> Self {
        let sessions = plan
            .sessions
            .iter()
            .map(|session| SessionStatus {
                setup: session.setup.as_ref().map(|_| TaskStatus::default()),
                tasks: vec![TaskStatus::default(); session.tasks.len()],
            })
            .collect();
        let finish = (plan.finish != Finish::KeepRunning).then(TaskStatus::default);
        Self::with_status(sessions, finish)
    }

    /// Track a single task, which becomes the first task of the first session.
    pub fn single_task() -> Self {
        let session = SessionStatus {
            setup: None,
            tasks: vec![TaskStatus::default()],
        };
        Self::with_status(vec![session], None)
    }

    fn with_status(sessions: Vec<SessionStatus>, finish: Option<TaskStatus>) -> Self {
        Self {
            status: RunStatus {
                seq: 0,
                state: RunState::Queued,
                sessions,
                finish,
                errors: Vec::new(),
            },
            positions: HashMap::new(),
            round: Vec::new(),
            round_ended: false,
        }
    }

    pub fn status(&self) -> &RunStatus {
        &self.status
    }

    /// The state of a task, or `None` if the plan has no task at the position.
    pub fn task_state(&self, position: TaskPosition) -> Option<TaskState> {
        Some(self.task(position)?.state)
    }

    pub fn set_state(&mut self, state: RunState) -> Event {
        self.status.state = state;
        self.event(EventBody::Run(state))
    }

    /// Set the state of the final step when it stops the environment, which is not a MaaCore task.
    pub fn set_finish(&mut self, state: TaskState) -> Option<Event> {
        self.set_task(TaskPosition::Finish, state)
    }

    /// Record an error that does not belong to a task. It makes the run fail.
    pub fn add_error(&mut self, error: impl Into<String>) -> Event {
        let error = error.into();
        self.status.errors.push(error.clone());
        self.event(EventBody::Error(error))
    }

    /// Add a task to the current round, with the ID that MaaCore returned for it.
    ///
    /// # Panics
    ///
    /// If the plan has no task at the position.
    pub fn add_task(&mut self, id: AsstTaskId, position: TaskPosition) {
        assert!(
            self.task(position).is_some(),
            "no task at {position:?} in the plan"
        );
        self.positions.insert(id, position);
        self.round.push(position);
    }

    /// Update the status with a callback of MaaCore.
    ///
    /// Two kinds are dropped: `AsyncCallInfo` only matters to the caller of an asynchronous call,
    /// and `ReportRequest`, which belongs to a [`Reporter`](crate::Reporter), contains the user IDs
    /// for the statistics sites.
    pub fn handle_callback(&mut self, kind: MessageKind, details: Value) -> Vec<Event> {
        if matches!(
            kind,
            MessageKind::AsyncCallInfo | MessageKind::ReportRequest
        ) {
            return Vec::new();
        }

        // The IDs start from 1. Subtasks of `StartUp` report 0 because MaaCore does not pass the ID
        // on to them.
        let id = details
            .get("taskid")
            .and_then(Value::as_i64)
            .filter(|id| *id != 0);
        let position = match id {
            Some(id) => {
                let position = AsstTaskId::try_from(id)
                    .ok()
                    .and_then(|id| self.positions.get(&id));
                let Some(position) = position else {
                    return Vec::new();
                };
                Some(*position)
            }
            None => None,
        };

        let detail = position.and_then(|position| self.update_detail(position, kind, &details));
        let mut events = vec![self.event(EventBody::Core {
            position,
            kind,
            details,
        })];
        if let Some(position) = position {
            events.extend(detail.map(|detail| self.event(EventBody::Detail { position, detail })));

            let state = match kind {
                MessageKind::TaskChainStart => Some(TaskState::Running),
                MessageKind::TaskChainCompleted => Some(TaskState::Succeeded),
                MessageKind::TaskChainError => Some(TaskState::Failed),
                MessageKind::TaskChainStopped => Some(TaskState::Stopped),
                _ => None,
            };
            events.extend(state.and_then(|state| self.set_task(position, state)));

            // Nothing of the round follows these two, because stopping also removes the tasks that
            // have not been started.
            if matches!(
                kind,
                MessageKind::AllTasksCompleted | MessageKind::TaskChainStopped
            ) && self.round.contains(&position)
            {
                self.round_ended = true;
            }
        }
        events
    }

    /// Whether all callbacks about the tasks of the current round have arrived.
    pub fn round_ended(&self) -> bool {
        self.round_ended
    }

    /// Declare that all callbacks of the current round have arrived even though none of them ended
    /// it, which happens if the tasks are stopped before the first one starts.
    pub fn settle_round(&mut self) {
        self.round_ended = true;
    }

    /// Settle the tasks of the current round and begin the next one.
    ///
    /// If the end of the round was not reported, for example because the worker died, the tasks
    /// without a result become [`TaskState::Unknown`].
    pub fn end_round(&mut self) -> Vec<Event> {
        let ended = std::mem::take(&mut self.round_ended);
        std::mem::take(&mut self.round)
            .into_iter()
            .filter_map(|position| {
                let state = match self.task(position)?.state {
                    TaskState::Pending if ended => TaskState::Skipped,
                    _ => TaskState::Unknown,
                };
                self.set_task(position, state)
            })
            .collect()
    }

    /// Settle all tasks whose purpose has already been achieved without running them.
    pub(crate) fn succeed_all(&mut self) -> Vec<Event> {
        self.task_positions()
            .into_iter()
            .filter_map(|position| self.set_task(position, TaskState::Succeeded))
            .collect()
    }

    /// Finish the run. The tasks that were never added to a round become [`TaskState::Skipped`].
    pub fn finish(&mut self, cancelled: bool) -> Vec<Event> {
        let mut events = self.end_round();
        for position in self.task_positions() {
            events.extend(self.set_task(position, TaskState::Skipped));
        }

        let states: Vec<_> = self
            .task_positions()
            .into_iter()
            .filter_map(|position| Some(self.task(position)?.state))
            .collect();
        let outcome = if cancelled {
            Outcome::Cancelled
        } else if states.contains(&TaskState::Unknown) {
            Outcome::Unknown
        } else if self.status.errors.is_empty()
            && states.iter().all(|state| *state == TaskState::Succeeded)
        {
            Outcome::Succeeded
        } else {
            Outcome::Failed
        };
        events.push(self.set_state(RunState::Finished(outcome)));
        events
    }

    fn event(&mut self, body: EventBody) -> Event {
        self.event_at(Timestamp::now(), body)
    }

    fn event_at(&mut self, time: Timestamp, body: EventBody) -> Event {
        self.status.seq += 1;
        Event {
            seq: self.status.seq,
            time,
            body,
        }
    }

    /// The first final state is kept: MaaCore reports a task as stopped even if it has just
    /// completed.
    fn set_task(&mut self, position: TaskPosition, state: TaskState) -> Option<Event> {
        let task = self.task_mut(position)?;
        if task.state.is_final() {
            return None;
        }
        let time = Timestamp::now();
        if state == TaskState::Running {
            task.started_at = Some(time);
        } else if task.state == TaskState::Running {
            task.ended_at = Some(time);
        }
        task.state = state;
        Some(self.event_at(time, EventBody::Task { position, state }))
    }

    /// Returns the new detail if the callback changes it.
    fn update_detail(
        &mut self,
        position: TaskPosition,
        kind: MessageKind,
        message: &Value,
    ) -> Option<TaskDetail> {
        let detail = &mut self.task_mut(position)?.detail;
        TaskDetail::update(detail, kind, message)
            .then(|| detail.clone())
            .flatten()
    }

    fn task(&self, position: TaskPosition) -> Option<&TaskStatus> {
        let sessions = &self.status.sessions;
        match position {
            TaskPosition::Setup { session } => sessions.get(session)?.setup.as_ref(),
            TaskPosition::Task { session, index } => sessions.get(session)?.tasks.get(index),
            TaskPosition::Finish => self.status.finish.as_ref(),
        }
    }

    fn task_mut(&mut self, position: TaskPosition) -> Option<&mut TaskStatus> {
        let sessions = &mut self.status.sessions;
        match position {
            TaskPosition::Setup { session } => sessions.get_mut(session)?.setup.as_mut(),
            TaskPosition::Task { session, index } => {
                sessions.get_mut(session)?.tasks.get_mut(index)
            }
            TaskPosition::Finish => self.status.finish.as_mut(),
        }
    }

    fn task_positions(&self) -> Vec<TaskPosition> {
        let mut positions = Vec::new();
        for (session, status) in self.status.sessions.iter().enumerate() {
            if status.setup.is_some() {
                positions.push(TaskPosition::Setup { session });
            }
            positions
                .extend((0..status.tasks.len()).map(|index| TaskPosition::Task { session, index }));
        }
        if self.status.finish.is_some() {
            positions.push(TaskPosition::Finish);
        }
        positions
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use MessageKind::*;
    use serde_json::json;

    use super::*;

    const SETUP: TaskPosition = TaskPosition::Setup { session: 0 };
    const FIRST: TaskPosition = TaskPosition::Task {
        session: 0,
        index: 0,
    };
    const SECOND: TaskPosition = TaskPosition::Task {
        session: 0,
        index: 1,
    };

    /// One session with a setup and two tasks.
    fn tracker(finish: &str) -> RunTracker {
        let plan = serde_json::from_value(json!({
            "sessions": [{
                "setup": { "task_type": "StartUp" },
                "tasks": [{ "task_type": "Fight" }, { "task_type": "Mall" }],
            }],
            "finish": finish,
        }))
        .unwrap();
        RunTracker::new(&plan)
    }

    fn send(tracker: &mut RunTracker, id: AsstTaskId, kinds: &[MessageKind]) -> Vec<Event> {
        kinds
            .iter()
            .flat_map(|kind| tracker.handle_callback(*kind, json!({ "taskid": id })))
            .collect()
    }

    /// Send the callbacks of a recognized stage, as the given fight task.
    fn send_drops(tracker: &mut RunTracker, id: AsstTaskId, stage: &str) -> Vec<Event> {
        let fight = |details| json!({ "taskid": id, "taskchain": "Fight", "details": details });
        let mut series = fight(json!({ "series": 2, "sanity_cost": 12 }));
        series["what"] = "FightTimes".into();
        let mut start = fight(json!({ "task": "StartButton2" }));
        start["subtask"] = "ProcessTask".into();
        let mut drops = fight(json!({ "stage": { "stageCode": stage }, "drops": [] }));
        drops["what"] = "StageDrops".into();
        [
            (SubTaskExtraInfo, series),
            (SubTaskStart, start),
            (SubTaskExtraInfo, drops),
        ]
        .into_iter()
        .flat_map(|(kind, details)| tracker.handle_callback(kind, details))
        .collect()
    }

    fn summary(tracker: &RunTracker, position: TaskPosition) -> String {
        let detail = tracker.task(position).unwrap().detail.as_ref();
        detail.map(ToString::to_string).unwrap_or_default()
    }

    fn state(tracker: &RunTracker, position: TaskPosition) -> TaskState {
        tracker.task(position).unwrap().state
    }

    fn outcome(tracker: &RunTracker) -> Outcome {
        match tracker.status().state {
            RunState::Finished(outcome) => outcome,
            state => panic!("not finished: {state:?}"),
        }
    }

    #[test]
    fn follow_successful_run() {
        let mut tracker = tracker("CloseGame");
        let mut events = vec![tracker.set_state(RunState::Running)];
        for tasks in [&[(1, SETUP)][..], &[(2, FIRST), (3, SECOND)], &[(
            4,
            TaskPosition::Finish,
        )]] {
            for (id, position) in tasks {
                tracker.add_task(*id, *position);
            }
            for (id, _) in tasks {
                assert!(!tracker.round_ended());
                events.extend(send(&mut tracker, *id, &[
                    TaskChainStart,
                    TaskChainCompleted,
                ]));
            }
            events.extend(send(&mut tracker, tasks[tasks.len() - 1].0, &[
                AllTasksCompleted,
            ]));
            assert!(tracker.round_ended());
            assert!(tracker.end_round().is_empty());
        }
        events.extend(tracker.finish(false));

        assert_eq!(outcome(&tracker), Outcome::Succeeded);
        let task = tracker.task(FIRST).unwrap();
        assert!(task.started_at.unwrap() <= task.ended_at.unwrap());

        let seqs: Vec<_> = events.iter().map(|event| event.seq).collect();
        assert_eq!(seqs, (1..=tracker.status().seq).collect::<Vec<_>>());
        let states: Vec<_> = events
            .into_iter()
            .filter_map(|event| match event.body {
                EventBody::Task { position, state } => Some((position, state)),
                _ => None,
            })
            .collect();
        assert_eq!(states[..4], [
            (SETUP, TaskState::Running),
            (SETUP, TaskState::Succeeded),
            (FIRST, TaskState::Running),
            (FIRST, TaskState::Succeeded),
        ]);
    }

    #[test]
    fn single_task() {
        let mut tracker = RunTracker::single_task();
        tracker.add_task(7, FIRST);
        send(&mut tracker, 7, &[
            TaskChainStart,
            TaskChainCompleted,
            AllTasksCompleted,
        ]);
        tracker.finish(false);
        assert_eq!(outcome(&tracker), Outcome::Succeeded);
    }

    #[test]
    fn failed_task_does_not_end_round() {
        let mut tracker = tracker("KeepRunning");
        tracker.add_task(1, FIRST);
        tracker.add_task(2, SECOND);
        send(&mut tracker, 1, &[
            TaskChainStart,
            SubTaskError,
            TaskChainError,
        ]);
        assert_eq!(state(&tracker, FIRST), TaskState::Failed);
        assert_eq!(state(&tracker, SECOND), TaskState::Pending);
        assert!(!tracker.round_ended());
    }

    #[test]
    fn subtask_error_does_not_fail_task() {
        let mut tracker = tracker("KeepRunning");
        tracker.add_task(1, FIRST);
        send(&mut tracker, 1, &[TaskChainStart, SubTaskError]);
        assert_eq!(state(&tracker, FIRST), TaskState::Running);
    }

    #[test]
    fn skip_tasks_after_failed_setup() {
        let mut tracker = tracker("KeepRunning");
        tracker.add_task(1, SETUP);
        send(&mut tracker, 1, &[
            TaskChainStart,
            TaskChainError,
            AllTasksCompleted,
        ]);
        tracker.finish(false);
        assert_eq!(state(&tracker, SETUP), TaskState::Failed);
        assert_eq!(state(&tracker, FIRST), TaskState::Skipped);
        assert_eq!(outcome(&tracker), Outcome::Failed);
    }

    #[test]
    fn cancel_running_task() {
        let mut tracker = tracker("KeepRunning");
        tracker.add_task(1, FIRST);
        tracker.add_task(2, SECOND);
        send(&mut tracker, 1, &[TaskChainStart, TaskChainStopped]);
        assert!(tracker.round_ended());
        tracker.finish(true);
        assert_eq!(state(&tracker, FIRST), TaskState::Stopped);
        assert_eq!(state(&tracker, SECOND), TaskState::Skipped);
        assert!(tracker.task(SECOND).unwrap().ended_at.is_none());
        assert_eq!(outcome(&tracker), Outcome::Cancelled);
    }

    #[test]
    fn keep_result_if_stopped_after_completion() {
        let mut tracker = tracker("KeepRunning");
        tracker.add_task(1, FIRST);
        send(&mut tracker, 1, &[TaskChainStart, TaskChainCompleted]);
        let events = send(&mut tracker, 1, &[TaskChainStopped]);
        assert!(matches!(events[..], [Event {
            body: EventBody::Core { .. },
            ..
        }]));
        assert_eq!(state(&tracker, FIRST), TaskState::Succeeded);
    }

    #[test]
    fn unknown_without_end_of_round() {
        let mut tracker = tracker("KeepRunning");
        tracker.add_task(1, SETUP);
        send(&mut tracker, 1, &[
            TaskChainStart,
            TaskChainCompleted,
            AllTasksCompleted,
        ]);
        tracker.end_round();
        // The second one may have been started as well.
        tracker.add_task(2, FIRST);
        tracker.add_task(3, SECOND);
        send(&mut tracker, 2, &[TaskChainStart]);
        tracker.add_error("The worker exited");
        tracker.finish(false);

        assert_eq!(state(&tracker, SETUP), TaskState::Succeeded);
        assert_eq!(state(&tracker, FIRST), TaskState::Unknown);
        assert_eq!(state(&tracker, SECOND), TaskState::Unknown);
        assert_eq!(outcome(&tracker), Outcome::Unknown);
    }

    #[test]
    fn stop_environment_without_task() {
        let mut tracker = tracker("StopEnv");
        tracker.set_finish(TaskState::Running).unwrap();
        tracker.set_finish(TaskState::Succeeded).unwrap();
        assert_eq!(state(&tracker, TaskPosition::Finish), TaskState::Succeeded);
    }

    #[test]
    fn error_fails_run() {
        let mut tracker = RunTracker::single_task();
        tracker.add_error("Failed to connect");
        tracker.finish(false);
        assert_eq!(state(&tracker, FIRST), TaskState::Skipped);
        assert_eq!(outcome(&tracker), Outcome::Failed);
        assert_eq!(tracker.status().errors, ["Failed to connect"]);
    }

    #[test]
    fn drop_callbacks_not_for_subscribers() {
        let mut tracker = tracker("KeepRunning");
        tracker.add_task(5, FIRST);
        // Left over from an earlier run in the same instance
        assert!(send(&mut tracker, 4, &[TaskChainStopped]).is_empty());
        assert!(!tracker.round_ended());
        for kind in [ReportRequest, AsyncCallInfo] {
            assert!(tracker.handle_callback(kind, json!({})).is_empty());
        }
        assert_eq!(tracker.status().seq, 0);
    }

    #[test]
    fn forward_callbacks_without_task() {
        let mut tracker = tracker("KeepRunning");
        for (kind, details) in [
            (ConnectionInfo, json!({ "what": "Connected" })),
            (SubTaskStart, json!({ "taskid": 0, "taskchain": "StartUp" })),
        ] {
            let events = tracker.handle_callback(kind, details.clone());
            assert_eq!(events.into_iter().map(|e| e.body).collect::<Vec<_>>(), [
                EventBody::Core {
                    position: None,
                    kind,
                    details
                }
            ]);
        }
    }

    #[test]
    fn collect_details_of_interleaved_tasks() {
        let mut tracker = tracker("KeepRunning");
        tracker.add_task(1, FIRST);
        tracker.add_task(2, SECOND);
        send(&mut tracker, 1, &[TaskChainStart]);
        send(&mut tracker, 2, &[TaskChainStart]);
        send_drops(&mut tracker, 1, "1-7");
        send_drops(&mut tracker, 2, "CE-6");
        send_drops(&mut tracker, 1, "1-7");
        send(&mut tracker, 2, &[TaskChainCompleted]);
        send_drops(&mut tracker, 1, "1-7");
        // Neither left over from an earlier run nor without an ID
        assert!(send_drops(&mut tracker, 9, "SK-5").is_empty());
        send_drops(&mut tracker, 0, "SK-5");

        assert_eq!(
            summary(&tracker, FIRST),
            "Fight 1-7 6 times, drops:\n1.\n2.\n3.\ntotal drops:\n"
        );
        assert_eq!(
            summary(&tracker, SECOND),
            "Fight CE-6 2 times, drops:\n1.\ntotal drops:\n"
        );
        assert_eq!(tracker.task(SETUP).unwrap().detail, None);
    }

    #[test]
    fn collect_details_per_session() {
        let session = json!({ "tasks": [{ "task_type": "Fight" }] });
        let plan = json!({ "sessions": [session, session] });
        let mut tracker = RunTracker::new(&serde_json::from_value(plan).unwrap());
        let [first, second] = [0, 1].map(|session| TaskPosition::Task { session, index: 0 });
        for (id, position, stage) in [(1, first, "1-7"), (2, second, "CE-6")] {
            tracker.add_task(id, position);
            send(&mut tracker, id, &[TaskChainStart]);
            send_drops(&mut tracker, id, stage);
            send(&mut tracker, id, &[TaskChainCompleted, AllTasksCompleted]);
            tracker.end_round();
        }

        for (position, stage) in [(first, "1-7"), (second, "CE-6")] {
            assert_eq!(
                summary(&tracker, position),
                format!("Fight {stage} 2 times, drops:\n1.\ntotal drops:\n")
            );
        }
    }

    #[test]
    fn events_reproduce_status() {
        /// What a subscriber does with an event.
        fn apply(subscriber: &mut RunTracker, event: Event) {
            assert_eq!(event.seq, subscriber.status.seq + 1);
            subscriber.status.seq = event.seq;
            match event.body {
                EventBody::Run(state) => subscriber.status.state = state,
                EventBody::Task { position, state } => {
                    let task = subscriber.task_mut(position).unwrap();
                    if state == TaskState::Running {
                        task.started_at = Some(event.time);
                    } else if task.state == TaskState::Running {
                        task.ended_at = Some(event.time);
                    }
                    task.state = state;
                }
                EventBody::Detail { position, detail } => {
                    subscriber.task_mut(position).unwrap().detail = Some(detail);
                }
                EventBody::Error(error) => subscriber.status.errors.push(error),
                EventBody::Core { .. } => {}
            }
        }

        let mut subscriber = tracker("CloseGame");
        let mut tracker = tracker("CloseGame");
        tracker.add_task(1, FIRST);
        tracker.add_task(2, SECOND);
        let steps: [fn(&mut RunTracker) -> Vec<Event>; 7] = [
            |tracker| vec![tracker.set_state(RunState::Running)],
            |tracker| send(tracker, 1, &[TaskChainStart]),
            |tracker| send_drops(tracker, 1, "1-7"),
            |tracker| send_drops(tracker, 1, "1-7"),
            |tracker| send(tracker, 1, &[TaskChainCompleted, TaskChainStopped]),
            |tracker| vec![tracker.add_error("The worker exited")],
            |tracker| tracker.finish(false),
        ];
        for step in steps {
            let events = serde_json::to_value(step(&mut tracker)).unwrap();
            for event in serde_json::from_value::<Vec<_>>(events).unwrap() {
                apply(&mut subscriber, event);
            }
            assert_eq!(subscriber.status(), tracker.status());
        }
        assert!(!summary(&subscriber, FIRST).is_empty());
    }

    #[test]
    #[should_panic(expected = "no task at Finish")]
    fn reject_task_not_in_plan() {
        tracker("KeepRunning").add_task(1, TaskPosition::Finish);
    }
}
