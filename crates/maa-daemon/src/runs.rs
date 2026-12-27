use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    sync::Arc,
};

use jiff::Timestamp;
use maa_executor::{CoreMessage, Event, Outcome, Phase, RunStatus, TaskPosition, TaskState};
use serde::{Deserialize, Serialize};
use tokio::{
    select,
    sync::{broadcast, watch},
};

use crate::{Error, Result};

/// The number of messages that are kept for each run until all subscribers have received them.
const MESSAGES: usize = 1024;
/// The number of finished runs that are kept.
const FINISHED: usize = 100;

/// The number of a run, starting at 1 for each [`Daemon`](crate::Daemon).
pub type RunId = u64;

/// A run and its progress, which is also its result once it has finished.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunInfo {
    /// The number of the run.
    pub id: RunId,
    /// The name to display, for example `run daily`.
    pub name: String,
    /// The name of the device, which is also the one of its
    /// [directory](maa_executor::device_dir).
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

/// A message of MaaCore during a run.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunMessage {
    /// The task that the message belongs to, or `None` if it does not belong to a particular one.
    pub at: Option<TaskPosition>,
    /// The message, which contains neither accounts nor user IDs.
    pub message: CoreMessage,
}

/// Something that has happened in a run.
#[derive(Clone, Debug)]
pub enum Notification {
    /// The run has changed.
    Updated(Arc<RunInfo>),
    /// MaaCore has sent a message, which is only useful for display.
    Message(RunMessage),
    /// This many messages are missing, because they were not received in time.
    Lagged(u64),
}

/// The notifications about a run.
///
/// They are limited: only the latest state of the run and its last messages are kept until they
/// are received. A slow reader never delays the run.
#[derive(Debug)]
pub struct Notifications {
    info: watch::Receiver<Arc<RunInfo>>,
    messages: broadcast::Receiver<RunMessage>,
    /// Whether all messages of a finished run have been received.
    drained: bool,
}

impl Notifications {
    /// Receives the next notification.
    ///
    /// Returns `None` after the one with the finished run, or right away if the run had already
    /// finished before the subscription.
    ///
    /// # Cancel safety
    ///
    /// This method is cancel safe. No notification is lost if the future is dropped.
    pub async fn recv(&mut self) -> Option<Notification> {
        use broadcast::error::RecvError;

        loop {
            select! {
                biased;
                message = self.messages.recv(), if !self.drained => match message {
                    Ok(message) => return Some(Notification::Message(message)),
                    Err(RecvError::Lagged(count)) => return Some(Notification::Lagged(count)),
                    Err(RecvError::Closed) => self.drained = true,
                },
                changed = self.info.changed() => {
                    changed.ok()?;
                    let info = self.info.borrow_and_update().clone();
                    if info.finished && !self.drained {
                        // It comes last, and no message is sent any more.
                        self.info.mark_changed();
                        continue;
                    }
                    return Some(Notification::Updated(info));
                }
            }
        }
    }
}

/// All runs that the daemon knows.
#[derive(Default)]
pub(crate) struct Runs {
    last_id: RunId,
    active: BTreeMap<RunId, Active>,
    /// The last runs that have finished, the oldest one first.
    finished: VecDeque<Arc<RunInfo>>,
    /// The devices that are being opened for a run that only exists if this succeeds.
    reserved: HashSet<String>,
    operations: usize,
    closing: Option<Closing>,
}

enum Closing {
    Shutdown,
    Restart,
}

/// A run that has not finished.
struct Active {
    info: watch::Sender<Arc<RunInfo>>,
    messages: broadcast::Sender<RunMessage>,
    cancel: watch::Sender<bool>,
    started: bool,
}

/// The access of a queue to one of its runs.
pub(crate) struct Handle {
    pub id: RunId,
    cancelled: watch::Receiver<bool>,
}

impl Handle {
    pub fn is_cancelled(&self) -> bool {
        *self.cancelled.borrow()
    }

    /// Waits until the run is cancelled. Never returns if it cannot be cancelled any more.
    pub async fn cancelled(&mut self) {
        if self
            .cancelled
            .wait_for(|cancelled| *cancelled)
            .await
            .is_err()
        {
            std::future::pending().await
        }
    }
}

impl Runs {
    /// Adds a run that waits for its turn. The ID and the reason for waiting are filled in.
    pub fn add(&mut self, mut info: RunInfo) -> Result<(Handle, Arc<RunInfo>, Notifications)> {
        self.check_open()?;
        self.last_id += 1;
        info.id = self.last_id;
        info.waiting = self.is_busy(&info.device).then_some(Waiting::Runs);

        let info = Arc::new(info);
        let (info_sender, info_receiver) = watch::channel(info.clone());
        let (message_sender, messages) = broadcast::channel(MESSAGES);
        let (cancel, cancelled) = watch::channel(false);
        self.active.insert(info.id, Active {
            info: info_sender,
            messages: message_sender,
            cancel,
            started: false,
        });
        let handle = Handle {
            id: info.id,
            cancelled,
        };
        let notifications = Notifications {
            info: info_receiver,
            messages,
            drained: false,
        };
        Ok((handle, info, notifications))
    }

    pub fn check_open(&self) -> Result<()> {
        match self.closing {
            None => Ok(()),
            Some(Closing::Shutdown) => Err(Error::ShuttingDown),
            Some(Closing::Restart) => Err(Error::Restarting),
        }
    }

    /// Stops accepting work only if there is nothing left to do.
    pub fn restart(&mut self) -> Result<()> {
        self.check_open()?;
        if !self.active.is_empty() || !self.reserved.is_empty() {
            return Err(Error::RestartRefused("a run has not finished"));
        }
        if self.operations != 0 {
            return Err(Error::RestartRefused("a device operation is in progress"));
        }
        self.closing = Some(Closing::Restart);
        Ok(())
    }

    pub fn begin_operation(&mut self, device: &str) -> Result<()> {
        self.check_idle(device)?;
        self.operations += 1;
        Ok(())
    }

    pub fn end_operation(&mut self) {
        self.operations -= 1;
    }

    /// Returns an error if there is already a run on a device.
    fn check_idle(&self, device: &str) -> Result<()> {
        self.check_open()?;
        if self.is_busy(device) {
            return Err(Error::Busy);
        }
        Ok(())
    }

    /// Reserves a device for a run that has to start immediately.
    pub fn reserve(&mut self, device: &str) -> Result<()> {
        self.check_idle(device)?;
        self.reserved.insert(device.to_owned());
        Ok(())
    }

    /// Ends the reservation of a device.
    pub fn release(&mut self, device: &str) {
        self.reserved.remove(device);
    }

    fn is_busy(&self, device: &str) -> bool {
        let mut active = self.active.values();
        self.reserved.contains(device) || active.any(|run| run.info.borrow().device == device)
    }

    /// Records that a run waits for another program.
    pub fn wait_for_program(&mut self, id: RunId) {
        self.update(id, |info| info.waiting = Some(Waiting::Program));
    }

    /// Records that a run starts. Returns `false` if it was cancelled before.
    pub fn start(&mut self, id: RunId) -> bool {
        let Some(run) = self.active.get_mut(&id) else {
            return false;
        };
        run.started = true;
        self.update(id, |info| info.waiting = None);
        true
    }

    /// Records the progress of a run after this event.
    pub fn progress(&mut self, id: RunId, status: &RunStatus, event: Event) {
        self.update(id, |info| {
            if info.status != *status {
                info.status = status.clone();
            }
        });
        if let Event::Message { at, message } = event
            && let Some(run) = self.active.get(&id)
        {
            // Nobody may be interested.
            let _ = run.messages.send(RunMessage { at, message });
        }
    }

    /// Changes a run, and notifies the subscribers if it is different now.
    fn update(&mut self, id: RunId, change: impl FnOnce(&mut RunInfo)) {
        if let Some(run) = self.active.get(&id) {
            run.info.send_if_modified(|info| {
                let mut changed = (**info).clone();
                change(&mut changed);
                let modified = changed != **info;
                if modified {
                    *info = Arc::new(changed);
                }
                modified
            });
        }
    }

    /// Records the final status of a run. Does nothing if it has already finished.
    pub fn finish(&mut self, id: RunId, status: RunStatus) {
        let Some(run) = self.active.remove(&id) else {
            return;
        };
        let info = Arc::new(RunInfo {
            finished: true,
            waiting: None,
            status,
            ..(**run.info.borrow()).clone()
        });
        self.finished.push_back(info.clone());
        if self.finished.len() > FINISHED {
            self.finished.pop_front();
        }
        // The subscribers wait for the end of the messages before they return the final status.
        drop(run.messages);
        run.info.send_replace(info);
    }

    /// Ends a run that the executor does not end.
    pub fn abandon(&mut self, id: RunId, outcome: Outcome, error: Option<String>) {
        if let Some(run) = self.active.get(&id) {
            let mut status = run.info.borrow().status.clone();
            end(&mut status, outcome, error);
            self.finish(id, status);
        }
    }

    pub fn cancel(&mut self, id: RunId) -> Result<()> {
        match self.active.get(&id) {
            Some(run) => {
                run.cancel.send_replace(true);
                if !run.started {
                    self.abandon(id, Outcome::Cancelled, None);
                }
                Ok(())
            }
            None if self.finished.iter().any(|info| info.id == id) => Ok(()),
            None => Err(Error::NotFound(id)),
        }
    }

    /// Cancels all runs, and accepts no other ones.
    pub fn close(&mut self) {
        self.closing.get_or_insert(Closing::Shutdown);
        let ids: Vec<_> = self.active.keys().copied().collect();
        for id in ids {
            let _ = self.cancel(id);
        }
    }

    pub fn list(&self) -> Vec<Arc<RunInfo>> {
        let active = self.active.values().map(|run| run.info.borrow().clone());
        let mut runs: Vec<_> = self.finished.iter().cloned().chain(active).collect();
        runs.sort_by_key(|info| info.id);
        runs
    }

    pub fn subscribe(&self, id: RunId) -> Result<(Arc<RunInfo>, Notifications)> {
        if let Some(run) = self.active.get(&id) {
            let info = run.info.subscribe();
            let messages = run.messages.subscribe();
            let current = info.borrow().clone();
            let drained = false;
            return Ok((current, Notifications {
                info,
                messages,
                drained,
            }));
        }
        let info = self.finished.iter().find(|info| info.id == id);
        let info = info.ok_or(Error::NotFound(id))?.clone();
        // The senders are gone, so there will be no notifications.
        let notifications = Notifications {
            info: watch::channel(info.clone()).1,
            messages: broadcast::channel(1).1,
            drained: true,
        };
        Ok((info, notifications))
    }
}

/// Ends all tasks and the run.
fn end(status: &mut RunStatus, outcome: Outcome, error: Option<String>) {
    let time = Timestamp::now();
    let mut events: Vec<_> = error.map(Event::Error).into_iter().collect();
    for (session, status) in status.sessions.iter().enumerate() {
        for (task, status) in status.tasks.iter().enumerate() {
            let state = match status.state {
                TaskState::Pending => TaskState::Skipped,
                TaskState::Running => TaskState::Unknown,
                _ => continue,
            };
            let at = TaskPosition { session, task };
            events.push(Event::Task { at, state, time });
        }
    }
    events.push(Event::Phase(Phase::Finished(outcome)));
    for event in &events {
        status.apply(event);
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_executor::{AutoReconnect, Behavior, EnvPlan, RunPlan, SessionPlan, TaskPlan};
    use maa_types::{MessageKind, TaskType};
    use serde_json::{Map, value::RawValue};

    use super::*;

    fn info() -> RunInfo {
        let task = TaskPlan {
            name: None,
            params: maa_executor::TaskParams::from_params(TaskType::Fight, Map::new()).unwrap(),
        };
        let plan = RunPlan {
            sessions: vec![SessionPlan {
                name: None,
                login: None,
                tasks: vec![task; 3],
            }],
            close_game: false,
            environment: EnvPlan::default(),
            behavior: Behavior {
                auto_reconnect: AutoReconnect::Never,
                deployment_with_pause: false,
            },
        };
        RunInfo {
            id: 0,
            name: "test".to_owned(),
            device: "a".to_owned(),
            finished: false,
            client: "test/1.0".to_owned(),
            submitted_at: Timestamp::now(),
            waiting: None,
            status: RunStatus::new(&plan),
        }
    }

    fn task(task: usize, state: TaskState) -> Event {
        Event::Task {
            at: TaskPosition { session: 0, task },
            state,
            time: Timestamp::now(),
        }
    }

    fn message() -> Event {
        Event::Message {
            at: None,
            message: CoreMessage {
                kind: MessageKind::SubTaskExtraInfo,
                details: RawValue::from_string("{}".to_owned()).unwrap(),
            },
        }
    }

    #[tokio::test]
    async fn slow_subscriber() {
        let mut runs = Runs::default();
        let (run, info, mut events) = runs.add(info()).unwrap();
        assert!(runs.start(run.id));
        let mut status = info.status.clone();
        for state in [TaskState::Running, TaskState::Succeeded] {
            let event = task(0, state);
            status.apply(&event);
            runs.progress(run.id, &status, event);
        }
        for _ in 0..MESSAGES + 10 {
            runs.progress(run.id, &status, message());
        }
        runs.abandon(run.id, Outcome::Cancelled, None);

        assert!(matches!(
            events.recv().await,
            Some(Notification::Lagged(10))
        ));
        for _ in 0..MESSAGES {
            let next = events.recv().await;
            assert!(matches!(next, Some(Notification::Message(_))));
        }
        // Only the latest state is left, and it comes last.
        let Some(Notification::Updated(info)) = events.recv().await else {
            panic!("expected the final state");
        };
        assert!(info.finished);
        assert!(events.recv().await.is_none());
    }

    #[tokio::test]
    async fn subscription() {
        let mut runs = Runs::default();
        let (run, info, _) = runs.add(info()).unwrap();
        let (current, mut events) = runs.subscribe(run.id).unwrap();
        assert_eq!(current, info);
        // Nothing has changed.
        runs.progress(run.id, &info.status, message());
        runs.wait_for_program(run.id);
        assert!(matches!(
            events.recv().await,
            Some(Notification::Message(_))
        ));
        let Some(Notification::Updated(info)) = events.recv().await else {
            panic!("expected another state");
        };
        assert_eq!(info.waiting, Some(Waiting::Program));

        runs.cancel(run.id).unwrap();
        let (current, mut events) = runs.subscribe(run.id).unwrap();
        assert!(current.finished && current.waiting.is_none());
        assert!(events.recv().await.is_none());
        assert!(matches!(runs.subscribe(2), Err(Error::NotFound(2))));
    }

    #[test]
    fn only_old_finished_runs_are_forgotten() {
        let mut runs = Runs::default();
        let (first, ..) = runs.add(info()).unwrap();
        for _ in 0..FINISHED + 5 {
            let (run, ..) = runs.add(info()).unwrap();
            runs.cancel(run.id).unwrap();
        }
        let ids: Vec<_> = runs.list().iter().map(|run| run.id).collect();
        assert_eq!(ids.len(), FINISHED + 1);
        assert_eq!((ids[0], ids[1]), (first.id, 7));
        assert!(matches!(runs.cancel(6), Err(Error::NotFound(6))));
    }

    #[test]
    fn interrupted_run_has_a_result() {
        use TaskState::*;

        let mut runs = Runs::default();
        let (run, info, _) = runs.add(info()).unwrap();
        runs.start(run.id);
        let mut status = info.status.clone();
        for event in [task(0, Running), task(0, Succeeded), task(1, Running)] {
            status.apply(&event);
            runs.progress(run.id, &status, event);
        }
        runs.abandon(run.id, Outcome::Failed, Some("interrupted".to_owned()));

        let status = &runs.list()[0].status;
        assert_eq!(status.phase, Phase::Finished(Outcome::Failed));
        assert_eq!(status.errors, ["interrupted"]);
        let states: Vec<_> = status.sessions[0].tasks.iter().map(|t| t.state).collect();
        assert_eq!(states, [Succeeded, Unknown, Skipped]);
    }
}
