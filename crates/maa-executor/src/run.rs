use std::{sync::Arc, time::Duration};

use jiff::Timestamp;
use maa_run_types::{
    DeviceKind, RunError,
    callback::{self, EventKind},
};
use maa_task_params::{TaskContext, TaskParams, start_up};
use maa_worker::{Error as WorkerError, Rejected, Task};
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::AbortHandle,
    time::{Instant, sleep_until},
};

use crate::{
    AutoReconnect, DeviceSpec, Event, Login, Outcome, Phase, RunPlan, RunStatus, SessionPlan,
    StopEnv, TaskPlan, TaskPosition, TaskState,
    control::{Control, Loaded, State},
    env::{Environment, MayStart},
    error::{Error, Result, describe},
    remaining::{Rest, rest},
};

/// The time that a task may take to stop. It is shorter in tests.
const STOP_LIMIT: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 60 });

/// A handle to a run. The run continues if this is dropped.
#[derive(Debug)]
pub struct Run {
    status: watch::Receiver<Arc<RunStatus>>,
    cancel: watch::Sender<bool>,
}

/// The events of a run in order.
///
/// They are buffered without a limit, so that a slow reader never delays the run. Keep receiving
/// them, or drop this if nobody is interested.
#[derive(Debug)]
pub struct Events(mpsc::UnboundedReceiver<Event>);

impl Run {
    /// Returns the current status, which includes at least all events that have been received.
    pub fn status(&self) -> Arc<RunStatus> {
        self.status.borrow().clone()
    }

    /// Requests the run to stop, and returns immediately.
    ///
    /// No further task is started, and the game and the environment are left as they are. The
    /// device can only be used again once the run has finished.
    pub fn cancel(&self) {
        self.cancel.send_replace(true);
    }

    /// Waits until the run has finished, and returns the final status.
    ///
    /// The device can be used again when this returns.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Interrupted`] if the run cannot finish, because its
    /// [`Device`](crate::Device) was dropped or because of an internal error. After an internal
    /// error, the device must be opened again.
    pub async fn wait(&self) -> Result<Arc<RunStatus>> {
        let mut status = self.status.clone();
        let finished = status.wait_for(|status| status.phase.is_finished());
        match finished.await {
            Ok(status) => Ok(status.clone()),
            Err(_) => Err(Error::Interrupted),
        }
    }
}

impl Events {
    /// Receives the next event.
    ///
    /// Returns `None` once the run has ended and all events have been received. The last one is
    /// [`Phase::Finished`] unless the run was interrupted.
    ///
    /// # Cancel safety
    ///
    /// This method is cancel safe. No event is lost if the future is dropped.
    pub async fn recv(&mut self) -> Option<Event> {
        self.0.recv().await
    }
}

/// The part of a run that the [`Device`](crate::Device) keeps. Dropping it interrupts the run.
pub(crate) struct Running {
    /// The channel that returns everything before the run is reported as finished.
    pub control: oneshot::Receiver<Box<Control>>,
    cancel: watch::Sender<bool>,
    task: AbortHandle,
}

impl Running {
    pub fn cancel(&self) {
        self.cancel.send_replace(true);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub(crate) fn start(control: Box<Control>, plan: RunPlan) -> (Run, Events, Running) {
    let (status_sender, status) = watch::channel(Arc::new(RunStatus::new(&plan)));
    let (event_sender, events) = mpsc::unbounded_channel();
    let (cancel, cancelled) = watch::channel(false);
    let (control_sender, control_receiver) = oneshot::channel();

    let mut execution = Execution {
        control,
        progress: Progress {
            status: status_sender,
            events: event_sender,
        },
        cancelled,
        prepared: None,
        started_env: false,
    };
    let task = tokio::spawn(async move {
        let outcome = execution.execute(&plan).await;
        let Execution {
            control, progress, ..
        } = execution;
        // There is no await between these two, so the task cannot be aborted there.
        let _ = control_sender.send(control);
        progress.emit(Event::Phase(Phase::Finished(outcome)));
    });

    let run = Run {
        status,
        cancel: cancel.clone(),
    };
    let running = Running {
        control: control_receiver,
        cancel,
        task: task.abort_handle(),
    };
    (run, Events(events), running)
}

struct Progress {
    status: watch::Sender<Arc<RunStatus>>,
    events: mpsc::UnboundedSender<Event>,
}

impl Progress {
    /// Updates the status with an event and sends it.
    fn emit(&self, event: Event) {
        self.status
            .send_if_modified(|status| RunStatus::apply_shared(status, &event));
        // Nobody may be interested.
        let _ = self.events.send(event);
    }

    /// Task chain callbacks describe one attempt, which may end before the task does.
    fn message(&self, attempt: Option<&mut Attempt>, message: callback::Event) {
        let (state, reason) = match &message.kind {
            EventKind::TaskChainStart => (TaskState::Running, None),
            EventKind::TaskChainCompleted => (TaskState::Succeeded, None),
            EventKind::TaskChainStopped => (TaskState::Stopped, None),
            EventKind::TaskChainError { error } => (
                TaskState::Failed,
                error.iter().chain(&message.why).find(|s| !s.is_empty()),
            ),
            EventKind::AllTasksCompleted { .. } => return,
            _ => {
                let at = attempt.and_then(|attempt| attempt.observe(&message));
                self.emit(Event::Message { at, message });
                return;
            }
        };
        // MaaCore reports completion even when the game has gone offline.
        if let Some(attempt) = attempt
            && message.task_id.is_some()
            && !attempt.offline
            && !attempt.state.is_final()
        {
            if let Some(reason) = reason {
                attempt.failure = Some(reason.clone());
            }
            attempt.set(self, state);
        }
    }

    /// Sets the state of a task unless it has already ended.
    ///
    /// The first final state is kept: MaaCore reports a task as stopped even if it has just
    /// completed, and a login may be repeated.
    fn task(&self, at: TaskPosition, state: TaskState) {
        let current = self.state(at);
        if current != state && !current.is_final() {
            let time = Timestamp::now();
            self.emit(Event::Task { at, state, time });
        }
    }

    fn error(&self, at: Option<TaskPosition>, message: impl Into<String>) {
        self.emit(Event::Error(RunError::new(at, message)));
    }

    fn state(&self, at: TaskPosition) -> TaskState {
        self.status.borrow().sessions[at.session].tasks[at.task].state
    }

    /// Ends a task that is not started any more, or not again after it was interrupted.
    fn give_up(&self, at: TaskPosition) {
        self.task(at, match self.state(at) {
            TaskState::Pending => TaskState::Skipped,
            _ => TaskState::Failed,
        });
    }
}

struct Execution {
    control: Box<Control>,
    progress: Progress,
    cancelled: watch::Receiver<bool>,
    /// Whether the last attempt to prepare the device succeeded. `None` before the first one.
    prepared: Option<bool>,
    /// Whether this run has started the environment.
    started_env: bool,
}

/// The reason why the remaining tasks are not executed.
#[derive(Debug)]
enum Stop {
    Cancelled,
    Failed(RunError),
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        Self::Failed(RunError::new(None, describe(&error)))
    }
}

/// The result of a task after which the run can go on.
#[derive(Debug, PartialEq)]
enum End {
    Succeeded,
    Failed,
    /// The game has gone offline.
    ///
    /// The status still tells that the task is running, so that it can be continued, unless MaaCore
    /// was lost as well.
    Offline,
}

/// A re-login executes the login task, but its failure belongs to the interrupted task.
#[derive(Clone, Copy)]
enum Step {
    Task(TaskPosition),
    Login(usize),
    Relogin(TaskPosition),
    Close,
}

impl Step {
    fn position(self) -> Option<TaskPosition> {
        match self {
            Self::Task(at) => Some(at),
            Self::Login(session) | Self::Relogin(TaskPosition { session, .. }) => {
                Some(TaskPosition { session, task: 0 })
            }
            Self::Close => None,
        }
    }

    fn contextualize(self, error: &mut RunError) {
        let (at, prefix) = match self {
            Self::Task(at) => (Some(at), ""),
            Self::Login(_) => (self.position(), "login failed: "),
            Self::Relogin(at) => (Some(at), "failed to log in again: "),
            Self::Close => (None, "failed to close the game: "),
        };
        error.at = at;
        error.message.insert_str(0, prefix);
    }

    fn fail(self, progress: &Progress, reason: impl Into<String>) -> End {
        let mut error = RunError::new(None, reason);
        self.contextualize(&mut error);
        progress.emit(Event::Error(error));
        End::Failed
    }
}

impl Execution {
    /// Executes the whole plan and returns the outcome.
    async fn execute(&mut self, plan: &RunPlan) -> Outcome {
        let mut result = self.sessions(plan).await;
        if !matches!(result, Err(Stop::Cancelled)) {
            if let Err(Stop::Failed(error)) = result {
                self.progress.emit(Event::Error(error));
            }
            result = self.finish(plan).await;
        }
        let cancelled = matches!(result, Err(Stop::Cancelled));
        if let Err(Stop::Failed(error)) = result {
            self.progress.emit(Event::Error(error));
        }

        // Without tasks, only the end of the run tells whether everything was done.
        let mut succeeded = self.progress.status.borrow().errors.is_empty()
            && !(cancelled && plan.sessions.is_empty());
        for at in plan.positions() {
            self.progress.give_up(at);
            succeeded &= self.progress.state(at) == TaskState::Succeeded;
        }
        if succeeded {
            Outcome::Succeeded
        } else if cancelled {
            Outcome::Cancelled
        } else {
            Outcome::Failed
        }
    }

    async fn sessions(&mut self, plan: &RunPlan) -> Result<(), Stop> {
        self.progress.emit(Event::Phase(Phase::Preparing));
        self.check(plan).await?;
        let Some(first) = plan.sessions.first() else {
            if plan.environment.start {
                self.start_env().await?;
            }
            // Closing the game connects to the device, but only if there is something to close.
            self.prepared = Some(true);
            return Ok(());
        };
        self.prepare(plan, first.login.is_some()).await?;

        self.progress.emit(Event::Phase(Phase::Running));
        for (index, session) in plan.sessions.iter().enumerate() {
            self.session(plan, index, session).await?;
            for at in plan.positions().filter(|at| at.session == index) {
                self.progress.give_up(at);
            }
        }
        Ok(())
    }

    /// Executes a session until nothing is left to do or the rest has to be skipped.
    async fn session(
        &mut self,
        plan: &RunPlan,
        index: usize,
        session: &SessionPlan,
    ) -> Result<(), Stop> {
        let at = |task| TaskPosition {
            session: index,
            task,
        };
        let login = session
            .login
            .as_ref()
            .map(|login| login_task(login, &self.control.spec));
        if let Some(login) = &login
            && !self.login(plan, Step::Login(index), login).await?
        {
            return Ok(());
        }

        let mut may_log_in = plan.behavior.auto_reconnect != AutoReconnect::Never;
        let mut interrupted = None;
        for (at, task) in (usize::from(login.is_some())..).map(at).zip(&session.tasks) {
            let mut next = Rest::Task(task.clone());
            while let Rest::Task(task_or_rest) = next {
                if let Some(previous) = interrupted.take() {
                    let Some(login) = login.as_ref().filter(|_| may_log_in) else {
                        self.progress.error(Some(previous), "the game went offline");
                        return Ok(());
                    };
                    may_log_in = plan.behavior.auto_reconnect == AutoReconnect::Always;
                    if !self.login(plan, Step::Relogin(previous), login).await? {
                        return Ok(());
                    }
                }
                if self.task(plan, Step::Task(at), &task_or_rest).await? != End::Offline {
                    break;
                }
                interrupted = Some(at);
                next = self.rest(at, task);
            }
        }
        Ok(())
    }

    /// Returns whether the remaining tasks of the session can be executed.
    async fn login(&mut self, plan: &RunPlan, step: Step, login: &TaskPlan) -> Result<bool, Stop> {
        if self.task(plan, step, login).await? != End::Succeeded {
            return Ok(false);
        }
        if let Step::Relogin(at) = step {
            self.progress.emit(Event::LoggedInAgain {
                session: at.session,
            });
        }
        Ok(true)
    }

    /// Determines what is left of a task that was interrupted because the game went offline.
    ///
    /// If that is nothing or unknown, the task ends here.
    fn rest(&self, at: TaskPosition, task: &TaskPlan) -> Rest {
        if self.progress.state(at).is_final() {
            // MaaCore was lost as well, and maybe its last messages.
            return Rest::Unknown;
        }
        let status = self.progress.status.borrow().clone();
        let done = &status.sessions[at.session].tasks[at.task].detail;
        let rest = rest(task, done);
        match rest {
            Rest::Task(_) => {}
            Rest::Nothing => self.progress.task(at, TaskState::Succeeded),
            Rest::Unknown => {
                self.progress.task(at, TaskState::Failed);
                self.progress.error(
                    Some(at),
                    format!(
                        "the game went offline, and this {} task cannot be continued",
                        task.params.kind(),
                    ),
                );
            }
        }
        rest
    }

    /// Finds mistakes in the plan before the device is touched.
    async fn check(&mut self, plan: &RunPlan) -> Result<(), Stop> {
        let context = plan.task_context(self.control.spec.client_type);
        let mut core_tasks = Vec::new();
        for session in &plan.sessions {
            if let Some(login) = &session.login {
                core_tasks.push(core_task(&login_task(login, &self.control.spec), context)?);
            }
            for task in &session.tasks {
                task.params.validate().map_err(|reason| {
                    Stop::Failed(RunError::new(
                        plan.positions().nth(core_tasks.len()),
                        reason,
                    ))
                })?;
                core_tasks.push(core_task(task, context)?);
            }
        }
        if core_tasks.is_empty() {
            return Ok(());
        }
        let progress = &self.progress;
        let mut hint = None;
        let mut on_message = |message: callback::Event| {
            if let Some(reason) = subtask_hint(&message) {
                hint = Some(reason);
            }
            progress.message(None, message);
        };
        let check = self.control.check(&core_tasks, &mut on_message);
        match until_cancelled(&mut self.cancelled, check).await? {
            Err(Error::Worker(WorkerError::Rejected(Rejected::InvalidTask { index }))) => {
                let mut message = "MaaCore did not accept the task parameters".to_owned();
                if let Some(hint) = hint {
                    message.push_str(", ");
                    message.push_str(&hint);
                }
                Err(Stop::Failed(RunError::new(
                    plan.positions().nth(index),
                    message,
                )))
            }
            result => Ok(result?),
        }
    }

    /// Starts the environment without connecting to the device.
    async fn start_env(&mut self) -> Result<(), Stop> {
        self.prepared = Some(false);
        let may_start = MayStart {
            env: true,
            game: false,
        };
        let start = self
            .control
            .ensure_running(may_start, &mut self.started_env);
        until_cancelled(&mut self.cancelled, start).await??;
        Ok(())
    }

    /// Starts the environment and the game if necessary and allowed, and connects to the device.
    async fn prepare(&mut self, plan: &RunPlan, start_game: bool) -> Result<(), Stop> {
        self.prepared = Some(false);
        let may_start = MayStart {
            env: plan.environment.start,
            game: start_game,
        };
        let progress = &self.progress;
        let mut on_message = |message| progress.message(None, message);
        let prepare = self
            .control
            .prepare(may_start, &mut self.started_env, &mut on_message);
        let loaded = until_cancelled(&mut self.cancelled, prepare).await??;
        let pause = plan.behavior.deployment_with_pause;
        let set = loaded.worker.set_deployment_with_pause(pause);
        if let Err(error) = until_cancelled(&mut self.cancelled, set).await? {
            loaded.state = State::Broken;
            return Err(Error::from(error).into());
        }
        self.prepared = Some(true);
        Ok(())
    }

    /// Records task failures here. Only a failure that prevents further tasks propagates.
    async fn task(&mut self, plan: &RunPlan, step: Step, task: &TaskPlan) -> Result<End, Stop> {
        let at = step.position();
        let core_task = core_task(task, plan.task_context(self.control.spec.client_type))?;
        // If this is cancelled, the task was not started. Afterwards, it has to be stopped.
        let mut loaded = self.ready(plan, step).await.map_err(|mut stop| {
            if let Stop::Failed(error) = &mut stop {
                step.contextualize(error);
            }
            stop
        })?;
        if let Err(error) = loaded.worker.start(&core_task).await {
            if let Some(at) = at {
                match error {
                    WorkerError::Rejected(_) => self.progress.give_up(at),
                    // Nobody knows whether it was started.
                    WorkerError::Lost(_) => self.progress.task(at, TaskState::Unknown),
                }
            }
            loaded.state = State::Broken;
            self.control.loaded = Some(loaded);
            return Ok(step.fail(&self.progress, describe(&error)));
        }
        self.follow(loaded, step).await
    }

    /// Records what happens until the task has ended, and stops it if necessary.
    async fn follow(&mut self, mut loaded: Loaded, step: Step) -> Result<End, Stop> {
        let mut attempt = Attempt {
            at: step.position(),
            state: TaskState::Pending,
            failure: None,
            offline: false,
            disconnected: false,
        };
        let mut cancelled = false;
        // Set once the task was asked to stop.
        let mut deadline = None;
        let failure = loop {
            if (cancelled || attempt.offline || attempt.disconnected) && deadline.is_none() {
                deadline = Some(Instant::now() + STOP_LIMIT);
                // If this fails, the worker is lost and the events end.
                let _ = loaded.worker.stop().await;
            }
            tokio::select! {
                event = loaded.events.recv() => match event {
                    Some(maa_worker::Event::Message(message)) => {
                        self.progress.message(Some(&mut attempt), message);
                    }
                    Some(maa_worker::Event::Finished { connected }) => {
                        if attempt.state == TaskState::Pending {
                            // MaaCore does not report a task that was stopped before it began.
                            attempt.skip(&self.progress);
                        } else if !attempt.offline {
                            attempt.set(&self.progress, TaskState::Unknown);
                        }
                        let succeeded = attempt.state == TaskState::Succeeded;
                        if !connected || !succeeded {
                            loaded.state = State::Broken;
                        }
                        self.control.loaded = Some(loaded);
                        if !connected && !succeeded && !attempt.offline {
                            break Some("the connection to the device was lost".to_owned());
                        }
                        break None;
                    }
                    None => break Some(describe(&loaded.worker.kill().await)),
                },
                () = cancellation(&mut self.cancelled), if !cancelled => cancelled = true,
                () = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                    loaded.worker.kill().await;
                    break Some(format!("the task did not stop within {STOP_LIMIT:?}"));
                }
            }
        };
        if let Some(error) = failure {
            attempt.set(&self.progress, TaskState::Unknown);
            step.fail(&self.progress, error);
            if !cancelled && !attempt.offline {
                return Ok(End::Failed);
            }
        }
        if cancelled {
            Err(Stop::Cancelled)
        } else if attempt.offline {
            Ok(match step {
                Step::Task(_) => End::Offline,
                _ => step.fail(&self.progress, "the game went offline"),
            })
        } else if attempt.state == TaskState::Succeeded {
            Ok(End::Succeeded)
        } else {
            let reason = attempt.failure.unwrap_or_else(|| {
                match attempt.state {
                    TaskState::Failed => "MaaCore reported a failure without a reason",
                    TaskState::Stopped => "MaaCore stopped the task",
                    TaskState::Skipped => "MaaCore did not start the task",
                    _ => "MaaCore did not report a task result",
                }
                .to_owned()
            });
            Ok(step.fail(&self.progress, reason))
        }
    }

    /// Returns a connected worker, and prepares the device again if anything went wrong since the
    /// last time.
    async fn ready(&mut self, plan: &RunPlan, step: Step) -> Result<Loaded, Stop> {
        let start_game = if matches!(self.control.env, Environment::Waydroid(_)) {
            // Only the first login was prepared before entering the running phase.
            // Later logins need the game in front even when the worker is still connected.
            let login = matches!(step, Step::Login(_) | Step::Relogin(_));
            if login && !matches!(step, Step::Login(0)) {
                self.prepare(plan, true).await?;
            }
            login
        } else {
            step.position()
                .is_some_and(|at| plan.sessions[at.session].login.is_some())
        };
        loop {
            if *self.cancelled.borrow() {
                return Err(Stop::Cancelled);
            }
            if let Some(loaded) = self.control.take_connected() {
                return Ok(loaded);
            }
            self.prepare(plan, start_game).await?;
        }
    }

    /// Stops the environment or closes the game.
    async fn finish(&mut self, plan: &RunPlan) -> Result<(), Stop> {
        // Nothing has been touched before the first preparation.
        let Some(prepared) = self.prepared else {
            return Ok(());
        };
        let stop_env = match plan.environment.stop {
            StopEnv::Never => false,
            StopEnv::IfStarted => self.started_env,
            StopEnv::Always => true,
        };
        if stop_env {
            self.progress.emit(Event::Phase(Phase::Finishing));
            until_cancelled(&mut self.cancelled, self.control.stop_env()).await??;
            return Ok(());
        }

        // Do not act on a device whose preparation failed.
        if !plan.close_game || !prepared {
            return Ok(());
        }
        if !until_cancelled(&mut self.cancelled, self.control.refresh_environment()).await?? {
            return Ok(());
        }
        self.progress.emit(Event::Phase(Phase::Finishing));
        let client_type = self.control.spec.client_type;
        if let Environment::Waydroid(device) = &self.control.env {
            let close = device.close_game(client_type);
            until_cancelled(&mut self.cancelled, close)
                .await?
                .map_err(Error::from)?;
            return Ok(());
        }
        let close = TaskPlan {
            name: None,
            params: TaskParams::CloseDown(Box::default()),
        };
        self.task(plan, Step::Close, &close).await?;
        Ok(())
    }
}

/// A subtask may recover. Only report it as a clue if MaaCore gives no reason for a failure.
fn subtask_hint(message: &callback::Event) -> Option<String> {
    let EventKind::SubTaskError(error) = &message.kind else {
        return None;
    };
    let reason = match &error.what {
        Some(callback::Failure::CopilotFileReadError) => "CopilotFileReadError",
        Some(callback::Failure::UnknownTask) => "UnknownTask",
        Some(callback::Failure::Unknown(what)) => what.as_str(),
        None => message.why.as_deref()?,
    };
    Some(format!("last subtask error: {reason}"))
}

/// An attempt to execute a task, which may not be the first one.
struct Attempt {
    at: Option<TaskPosition>,
    state: TaskState,
    failure: Option<String>,
    offline: bool,
    disconnected: bool,
}

impl Attempt {
    /// Records interruptions even when the message has no task ID.
    fn observe(&mut self, message: &callback::Event) -> Option<TaskPosition> {
        self.offline |= message.offline_prompt();
        if let EventKind::ConnectionInfo(info) = &message.kind {
            self.disconnected |= info.lost();
        }
        message.task_id?;
        if !self.state.is_final()
            && let Some(hint) = subtask_hint(message)
        {
            self.failure = Some(hint);
        }
        self.at
    }

    /// Sets the state of the task. Does nothing if it has already ended.
    fn set(&mut self, progress: &Progress, state: TaskState) {
        if !self.state.is_final() {
            self.state = state;
            if let Some(at) = self.at {
                progress.task(at, state);
            }
        }
    }

    /// Ends an attempt that never began. An earlier one may have started the task.
    fn skip(&mut self, progress: &Progress) {
        self.state = TaskState::Skipped;
        if let Some(at) = self.at {
            progress.give_up(at);
        }
    }
}

/// Returns the login task, including game startup unless Waydroid handled it.
fn login_task(login: &Login, spec: &DeviceSpec) -> TaskPlan {
    TaskPlan {
        name: None,
        params: TaskParams::StartUp(Box::new(start_up::Params {
            start_game_enabled: Some(!matches!(spec.device, DeviceKind::Waydroid { .. })),
            account_name: login.account.clone(),
        })),
    }
}

fn core_task(task: &TaskPlan, context: TaskContext<'_>) -> Result<Task, Stop> {
    Task::new(task.params.kind(), &task.params.build(context))
        .map_err(|error| Stop::Failed(RunError::new(None, error.to_string())))
}

/// Waits for an operation, but drops it if the run is cancelled.
async fn until_cancelled<T>(
    cancelled: &mut watch::Receiver<bool>,
    operation: impl Future<Output = T>,
) -> Result<T, Stop> {
    tokio::select! {
        biased;
        () = cancellation(cancelled) => Err(Stop::Cancelled),
        result = operation => Ok(result),
    }
}

async fn cancellation(cancelled: &mut watch::Receiver<bool>) {
    if cancelled.wait_for(|cancelled| *cancelled).await.is_err() {
        // Nobody is left who could cancel it.
        std::future::pending().await
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_types::{ClientType, TaskType};
    use serde_json::{from_value, json};

    use super::{TaskState::*, *};
    use crate::testing::{
        Program, cancel, execute, outcome, plan, spec, states, wait_for_task, wait_until,
    };

    fn preparations(mut calls: Vec<String>) -> Vec<String> {
        calls.retain(|call| {
            ["load", "connect", "screencap"].contains(&call.split(' ').next().unwrap())
        });
        calls
    }

    fn at(session: usize, task: usize) -> Option<TaskPosition> {
        Some(TaskPosition { session, task })
    }

    #[test]
    fn display_messages_share_the_snapshot() {
        let initial = Arc::new(RunStatus::new(&plan(&[("login", &["task", "offline"])])));
        let (status, current) = watch::channel(initial.clone());
        let (events, mut received) = mpsc::unbounded_channel();
        let progress = Progress { status, events };
        for (at, kind) in [
            (
                None,
                EventKind::ConnectionInfo(callback::ConnectionInfo::UuidGot),
            ),
            (at(0, 1), EventKind::Step(callback::Step::TraderEntered)),
            // The same observation would update a Fight, but this is a Custom task.
            (at(0, 1), EventKind::Step(callback::Step::BattleStarted)),
        ] {
            let message = callback::Event::new(kind);
            progress.emit(Event::Message { at, message });
            assert!(matches!(received.try_recv(), Ok(Event::Message { .. })));
            assert!(Arc::ptr_eq(&initial, &current.borrow()));
            assert!(!current.has_changed().unwrap());
        }
        let message = callback::Event::new(EventKind::Step(callback::Step::BattleStarted));
        progress.emit(Event::Message {
            at: at(0, 2),
            message,
        });
        assert!(current.has_changed().unwrap());
        assert_ne!(*initial, **current.borrow());
    }

    fn only_error(status: &RunStatus) -> &RunError {
        let [error] = &status.errors[..] else {
            panic!("expected one error, got {:?}", status.errors);
        };
        error
    }

    /// Everything that happens on the device in a run without failures.
    #[tokio::test]
    async fn two_accounts() {
        let program = Program::new();
        let mut device = program.open("good");
        let mut both = plan(&[("login1", &["a", "b"]), ("login2", &["c"])]);
        both.close_game = true;
        both.behavior.deployment_with_pause = true;
        let status = execute(&mut device, both).await;

        assert_eq!(outcome(&status), Outcome::Succeeded);
        assert_eq!(states(&status), [vec![Succeeded; 3], vec![Succeeded; 2]]);
        assert!(status.sessions[1].tasks[1].ended_at >= status.sessions[0].tasks[0].started_at);
        let mut calls = vec!["load".to_owned()];
        for name in ["login1", "a", "b", "login2", "c"] {
            calls.push(format!("append {name}"));
        }
        calls.extend(["stop", "connect good", "deployment_with_pause true"].map(ToOwned::to_owned));
        // MaaCore never knows more than one task.
        for name in ["login1", "a", "b", "login2", "c", "CloseDown"] {
            calls.extend([format!("append {name}"), "start".to_owned()]);
        }
        assert_eq!(program.take_calls("good"), calls);
        device.close().await;
    }

    #[tokio::test]
    async fn go_on_after_failures() {
        let program = Program::new();
        let mut device = program.open("good");
        for (failing, expected, message, calls) in [
            (
                ("fail", &["a"][..]),
                &[Failed, Skipped][..],
                "login failed",
                &["load", "connect good"][..],
            ),
            (
                ("a", &["fail", "b"]),
                &[Succeeded, Failed, Succeeded],
                "without a reason",
                &["screencap"],
            ),
            (
                ("a", &["disconnect", "b"]),
                &[Succeeded, Stopped, Succeeded],
                "the connection to the device was lost",
                &["screencap"],
            ),
            (
                ("a", &["crash", "b"]),
                &[Succeeded, Unknown, Succeeded],
                "The MaaCore process has ended",
                &["screencap"],
            ),
            (
                ("a", &["disconnect+stuck", "b"]),
                &[Succeeded, Unknown, Succeeded],
                "the task did not stop within",
                &["screencap"],
            ),
        ] {
            let status = execute(&mut device, plan(&[failing, ("", &["c"])])).await;
            assert_eq!(outcome(&status), Outcome::Failed);
            assert_eq!(states(&status), [expected, &[Succeeded]]);
            let error = only_error(&status);
            let task = usize::from(expected[0] == Succeeded);
            assert_eq!(error.at, at(0, task));
            assert!(error.message.contains(message), "{error:?}");
            // MaaCore is reused until something goes wrong.
            let calls = [calls, &["load", "connect good"]].concat();
            assert_eq!(preparations(program.take_calls("good")), calls);
        }
        device.close().await;
    }

    #[tokio::test]
    async fn failed_connection_ends_the_run() {
        let program = Program::new();
        let mut device = program.open("bad");
        let mut both = plan(&[("login1", &["a"]), ("login2", &["b"])]);
        both.close_game = true;
        let status = execute(&mut device, both).await;
        assert_eq!(outcome(&status), Outcome::Failed);
        assert_eq!(states(&status), [[Skipped; 2]; 2]);
        let error = only_error(&status);
        assert_eq!(error.at, None);
        assert!(error.message.contains("ConfigNotFound"));
        let calls = program.take_calls("bad");
        assert_eq!(
            calls.iter().filter(|call| **call == "connect bad").count(),
            1
        );
        assert!(!calls.contains(&"start".to_owned()));
        device.close().await;
    }

    /// MaaCore only notices when it looks at the device, or right after it has connected.
    #[tokio::test]
    async fn connection_lost_in_the_meantime() {
        let program = Program::new();
        for (address, calls) in [
            ("resized", ["screencap", "load", "connect resized"]),
            ("vanish", ["screencap", "load", "connect vanish"]),
        ] {
            let mut device = program.open(address);
            let status = execute(&mut device, plan(&[("", &["a"])])).await;
            assert_eq!(outcome(&status), Outcome::Succeeded);
            program.take_calls(address);
            let status = execute(&mut device, plan(&[("", &["a"])])).await;
            assert_eq!(outcome(&status), Outcome::Succeeded);
            assert_eq!(preparations(program.take_calls(address)), calls);
            device.close().await;
        }

        let mut device = program.open("drop");
        let status = execute(&mut device, plan(&[("", &["a"])])).await;
        assert_eq!(states(&status), [[Skipped]]);
        assert_eq!(only_error(&status).message, "The device is not connected");
        device.close().await;
    }

    #[test]
    fn resume_with_the_same_run_settings() {
        let mut plan = plan(&[("login", &["a"])]);
        plan.report.penguin = Some(maa_run_types::Report {
            id: Some("1234".into()),
        });
        plan.sessions[0].tasks[0] = from_value(json!({
            "type": "Fight", "params": { "times": 6 }
        }))
        .unwrap();
        let wire = json!(plan);
        assert_eq!(wire["report"], json!({"penguin":{"id":"1234"}}));
        assert_eq!(
            wire["sessions"][0]["tasks"][0]["params"],
            json!({"times":6})
        );
        let plan: RunPlan = from_value(wire).unwrap();
        let context = plan.task_context(ClientType::YoStarKR);
        let task = &plan.sessions[0].tasks[0];
        let done = crate::TaskDetail::Fight(crate::FightDetail {
            times: 2,
            ..Default::default()
        });
        let Rest::Task(remaining) = rest(task, &done) else {
            panic!("four runs left")
        };
        for (task, times) in [(task, 6), (&remaining, 4)] {
            let worker_task = core_task(task, context).unwrap();
            let params: serde_json::Value = serde_json::from_str(worker_task.params.get()).unwrap();
            assert_eq!(
                params,
                json!({
                    "times": times, "client_type": "YoStarKR", "server": "KR",
                    "report_to_penguin": true, "penguin_id": "1234"
                })
            );
        }
    }

    #[tokio::test]
    async fn invalid_manual_plan_is_rejected_before_connecting() {
        let program = Program::new();
        let mut device = program.open("good");
        let mut invalid = plan(&[("login", &["a"])]);
        invalid.sessions[0].tasks[0].params = TaskParams::Copilot(Box::default());
        let status = execute(&mut device, invalid).await;
        let error = only_error(&status);
        assert_eq!(error.at, at(0, 1));
        assert!(error.message.contains("filename"));
        assert!(program.take_calls("good").is_empty());
        device.close().await;
    }

    #[tokio::test]
    async fn check_all_parameters_first() {
        let program = Program::new();
        let mut device = program.open("good");
        let mut invalid = plan(&[("login1", &["a"]), ("login2", &["b", "invalid"])]);
        invalid.sessions[1].tasks[1].name = Some("my copilot".to_owned());
        let (run, mut events) = device.run(invalid).unwrap();
        let mut explained = false;
        while let Some(event) = events.recv().await {
            explained |= matches!(event, Event::Message {
                at: None,
                message: callback::Event {
                    kind: EventKind::SubTaskError(callback::SubTaskError {
                        what: Some(callback::Failure::CopilotFileReadError),
                        ..
                    }),
                    ..
                }
            });
        }
        assert!(explained);
        let status = run.wait().await.unwrap();
        assert_eq!(states(&status), [vec![Skipped; 2], vec![Skipped; 3]]);
        let error = only_error(&status);
        assert_eq!(error.at, at(1, 2));
        assert!(error.message.contains("parameters"));
        assert!(error.message.contains("CopilotFileReadError"));
        assert!(
            !program
                .take_calls("good")
                .contains(&"connect good".to_owned())
        );

        // The same worker can go on.
        let status = execute(&mut device, plan(&[("", &["a"])])).await;
        assert_eq!(outcome(&status), Outcome::Succeeded);
        assert!(!program.take_calls("good").contains(&"load".to_owned()));
        device.close().await;
    }

    #[tokio::test]
    async fn cancel_tasks() {
        let program = Program::new();
        let mut device = program.open("good");
        for (login, running, expected) in [
            ("a", "long", [Succeeded, Stopped, Skipped]),
            // It has to be killed.
            ("a", "stuck", [Succeeded, Unknown, Skipped]),
        ] {
            let mut both = plan(&[(login, &[running, "b"]), ("login2", &["c"])]);
            both.close_game = true;
            let (run, mut events) = device.run(both).unwrap();
            wait_for_task(&mut events, 1).await;
            let status = cancel(&run).await;
            assert_eq!(outcome(&status), Outcome::Cancelled);
            assert_eq!(states(&status), [&expected[..], &[Skipped; 2]]);
            assert_eq!(status.errors.len(), usize::from(running == "stuck"));
            assert!(
                !program
                    .take_calls("good")
                    .contains(&"append CloseDown".to_owned())
            );

            let status = execute(&mut device, plan(&[("", &["a"])])).await;
            assert_eq!(outcome(&status), Outcome::Succeeded);
        }
        device.close().await;
    }

    #[tokio::test]
    async fn cancel_before_the_first_task() {
        let program = Program::new();
        // MaaCore never answers.
        let mut device = program.open("hang");
        let (run, mut events) = device.run(plan(&[("", &["a"])])).unwrap();
        wait_until(|| run.status().phase == Phase::Preparing).await;
        wait_until(|| program.calls("hang").contains("connect")).await;
        let status = cancel(&run).await;
        assert_eq!(outcome(&status), Outcome::Cancelled);
        assert_eq!(states(&status), [[Skipped]]);
        assert!(status.errors.is_empty());
        while let Some(event) = events.recv().await {
            assert!(!matches!(
                event,
                Event::Phase(Phase::Running | Phase::Finishing)
            ));
        }

        program.take_calls("hang");
        let mut without_tasks = plan(&[]);
        without_tasks.close_game = true;
        for plan in [plan(&[("", &["a"])]), without_tasks] {
            let (run, _) = device.run(plan).unwrap();
            assert_eq!(outcome(&cancel(&run).await), Outcome::Cancelled);
        }
        assert!(
            !program
                .take_calls("hang")
                .contains(&"connect hang".to_owned())
        );
        device.close().await;
    }

    /// MaaCore then reports the task as stopped, although it has completed.
    #[tokio::test]
    async fn cancel_right_after_a_task() {
        let program = Program::new();
        let mut device = program.open("good");
        let (run, _) = device.run(plan(&[("", &["delay", "a"])])).unwrap();
        wait_until(|| states(&run.status()) == [[Succeeded, Pending]]).await;
        let status = cancel(&run).await;
        assert_eq!(outcome(&status), Outcome::Cancelled);
        assert_eq!(states(&status), [[Succeeded, Skipped]]);
        device.close().await;
    }

    /// The game can also be closed without executing anything before.
    #[tokio::test]
    async fn close_the_game_only() {
        let program = Program::new();
        for (address, task, expected) in [
            ("good", "append CloseDown", Outcome::Succeeded),
            ("sticky", "append fail", Outcome::Failed),
        ] {
            let mut device = program.open(address);
            let mut plan = plan(&[]);
            plan.close_game = true;
            let status = execute(&mut device, plan).await;
            assert_eq!(outcome(&status), expected);
            let mut calls = program.take_calls(address);
            calls.retain(|call| call.starts_with("append"));
            assert_eq!(calls, [task]);
            device.close().await;
        }
    }

    #[tokio::test]
    async fn game_that_cannot_be_closed() {
        let program = Program::new();
        let mut device = program.open("sticky");
        let mut plan = plan(&[("", &["a"])]);
        plan.close_game = true;
        let status = execute(&mut device, plan).await;
        assert_eq!(outcome(&status), Outcome::Failed);
        assert_eq!(states(&status), [[Succeeded]]);
        let error = only_error(&status);
        assert_eq!(error.at, None);
        assert!(error.message.contains("failed to close the game"));
        device.close().await;
    }

    #[tokio::test]
    async fn cancel_too_late() {
        let program = Program::new();
        let mut device = program.open("good");
        let mut plan = plan(&[("", &["a"])]);
        plan.close_game = true;
        let (run, mut events) = device.run(plan).unwrap();
        while let Some(event) = events.recv().await {
            if matches!(event, Event::Phase(Phase::Finishing)) {
                run.cancel();
            }
        }
        assert_eq!(outcome(&run.status()), Outcome::Succeeded);
        device.close().await;
    }

    #[tokio::test]
    async fn log_in_again() {
        use AutoReconnect::{Always, Never, Once};

        let program = Program::new();
        for (address, option, login, tasks, expected, relogins, error) in [
            (
                "never",
                Never,
                "login",
                &["offline", "a"][..],
                &[Succeeded, Failed, Skipped][..],
                0,
                Some(("went offline", 1)),
            ),
            (
                "once",
                Once,
                "login",
                &["offline", "a"],
                &[Succeeded; 3],
                1,
                None,
            ),
            (
                "twice",
                Once,
                "login",
                &["offline", "offline", "a"],
                &[Succeeded, Succeeded, Failed, Skipped],
                1,
                Some(("went offline", 2)),
            ),
            (
                "always",
                Always,
                "login",
                &["offline", "offline", "a"],
                &[Succeeded; 4],
                2,
                None,
            ),
            (
                "rejected",
                Always,
                "online",
                &["offline", "a"],
                &[Succeeded, Failed, Skipped],
                0,
                Some(("failed to log in again", 1)),
            ),
            (
                "without_login",
                Always,
                "",
                &["offline", "a"],
                &[Failed, Skipped],
                0,
                Some(("went offline", 0)),
            ),
            (
                "during_login",
                Always,
                "offline",
                &["a"],
                &[Succeeded; 2],
                0,
                None,
            ),
        ] {
            let mut device = program.open(address);
            let mut both = plan(&[(login, tasks), ("", &["b"])]);
            both.behavior.auto_reconnect = option;
            let status = execute(&mut device, both).await;
            assert_eq!(states(&status), [expected, &[Succeeded]], "{address}");
            assert_eq!(status.sessions[0].relogins, relogins, "{address}");
            assert_eq!(status.sessions[1].relogins, 0, "{address}");
            if let Some((message, task)) = error {
                let recorded = only_error(&status);
                assert!(
                    recorded.message.contains(message),
                    "{address}: {recorded:?}"
                );
                assert_eq!(recorded.at, at(0, task), "{address}");
            } else {
                assert!(status.errors.is_empty(), "{address}");
            }
            let succeeded = expected.iter().all(|state| *state == Succeeded);
            assert_eq!(outcome(&status) == Outcome::Succeeded, succeeded);
            device.close().await;
        }
    }

    #[tokio::test]
    async fn errors_distinguish_failed_tasks_from_failed_recovery() {
        let program = Program::new();
        let mut device = program.open("good");
        let mut both = plan(&[("", &["fail"]), ("online", &["offline", "b"])]);
        both.behavior.auto_reconnect = AutoReconnect::Once;
        let status = execute(&mut device, both).await;

        assert_eq!(states(&status), [&[Failed][..], &[
            Succeeded, Failed, Skipped
        ]]);
        let [first, second] = status.errors.as_slice() else {
            panic!("{:?}", status.errors)
        };
        assert_eq!(first.at, at(0, 0));
        assert!(first.message.contains("without a reason"));
        assert_eq!(second.at, at(1, 1));
        assert!(second.message.contains("failed to log in again"));
        device.close().await;
    }

    #[tokio::test]
    async fn continue_with_the_rest() {
        let program = Program::new();
        let mut device = program.open("good");
        let mut plan = plan(&[("login", &["a", "offline", "b"])]);
        plan.behavior.auto_reconnect = AutoReconnect::Once;
        plan.sessions[0].tasks[1] = from_value(json!({
            "type": "Fight", "params": {"stage": "offline", "times": 10}
        }))
        .unwrap();
        let (run, mut events) = device.run(plan).unwrap();
        let mut transitions = Vec::new();
        while let Some(event) = events.recv().await {
            match event {
                Event::Task { at, state, .. } if at.task == 2 => transitions.push(state),
                Event::LoggedInAgain { session: 0 } => assert_eq!(transitions, [Running]),
                Event::Message { message, .. } => assert!(!matches!(
                    message.kind,
                    EventKind::TaskChainCompleted | EventKind::AllTasksCompleted { .. }
                )),
                _ => {}
            }
        }
        assert_eq!(outcome(&run.status()), Outcome::Succeeded);
        assert_eq!(run.status().sessions[0].relogins, 1);
        assert_eq!(transitions, [Running, Succeeded]);

        let mut calls = program.take_calls("good");
        calls.retain(|call| call.starts_with("append"));
        // After those of the check.
        assert_eq!(calls[4..], [
            "append login",
            "append a",
            "append offline 10",
            "append login",
            "append offline 7",
            "append b",
        ]);
        device.close().await;
    }

    /// Without anything left to do, it does not log in again either.
    #[tokio::test]
    async fn interrupted_tasks_that_do_not_continue() {
        let copilot = Some("the game went offline, and this Copilot task cannot be continued");
        let program = Program::new();
        for (address, kind, times, tasks, state, error, calls) in [
            (
                "copilot",
                TaskType::Copilot,
                9,
                &["offline"][..],
                Failed,
                copilot,
                &["offline 9"][..],
            ),
            (
                "copilot_first",
                TaskType::Copilot,
                9,
                &["offline", "a"],
                Failed,
                copilot,
                &["offline 9", "login", "a"],
            ),
            // It has already started three battles.
            (
                "limit",
                TaskType::Fight,
                3,
                &["offline"],
                Succeeded,
                None,
                &["offline 3"],
            ),
            (
                "limit_first",
                TaskType::Fight,
                3,
                &["offline", "a"],
                Succeeded,
                None,
                &["offline 3", "login", "a"],
            ),
        ] {
            let mut device = program.open(address);
            let mut plan = plan(&[("login", tasks)]);
            plan.behavior.auto_reconnect = AutoReconnect::Once;
            let interrupted = &mut plan.sessions[0].tasks[0];
            let (field, limit) = if kind == TaskType::Copilot {
                ("filename", "loop_times")
            } else {
                ("stage", "times")
            };
            let params = serde_json::Map::from_iter([
                (field.to_owned(), "offline".into()),
                (limit.to_owned(), times.into()),
            ]);
            interrupted.params = crate::TaskParams::from_params(kind, params).unwrap();
            let status = execute(&mut device, plan).await;
            let expected = [Succeeded, state, Succeeded];
            assert_eq!(states(&status), [&expected[..=tasks.len()]], "{address}");
            assert!(
                status.errors.iter().map(|e| e.message.as_str()).eq(error),
                "{address}"
            );

            let mut actual = program.take_calls(address);
            actual.retain(|call| call.starts_with("append"));
            // After those of the check and the first login.
            let calls: Vec<_> = calls.iter().map(|call| format!("append {call}")).collect();
            assert_eq!(actual[tasks.len() + 2..], calls);
            device.close().await;
        }
    }

    /// The last messages may be missing, so the task is not continued. The others still need a
    /// login.
    #[tokio::test]
    async fn crash_after_going_offline() {
        let program = Program::new();
        for (address, option, state, errors, calls) in [
            ("never", AutoReconnect::Never, Skipped, 2, &[][..]),
            ("once", AutoReconnect::Once, Succeeded, 1, &["login", "a"]),
        ] {
            let mut device = program.open(address);
            let mut plan = plan(&[("login", &["offline+crash", "a"])]);
            plan.behavior.auto_reconnect = option;
            let status = execute(&mut device, plan).await;
            assert_eq!(states(&status), [[Succeeded, Unknown, state]]);
            assert_eq!(status.errors.len(), errors, "{:?}", status.errors);
            assert!(status.errors.iter().all(|error| error.at == at(0, 1)));

            let mut actual = program.take_calls(address);
            actual.retain(|call| call.starts_with("append"));
            // After those of the check, the first login and the crash.
            let calls: Vec<_> = calls.iter().map(|call| format!("append {call}")).collect();
            assert_eq!(actual[5..], calls);
            device.close().await;
        }
    }

    #[tokio::test]
    async fn cancel_instead_of_logging_in_again() {
        let program = Program::new();
        let mut device = program.open("good");
        let mut plan = plan(&[("login", &["offline", "a"])]);
        plan.behavior.auto_reconnect = AutoReconnect::Always;
        let (run, mut events) = device.run(plan).unwrap();
        wait_for_task(&mut events, 1).await;
        while !matches!(events.recv().await.unwrap(), Event::Message { message, .. } if message.offline_prompt())
        {
        }
        let status = cancel(&run).await;
        assert_eq!(outcome(&status), Outcome::Cancelled);
        assert_eq!(states(&status), [[Succeeded, Failed, Skipped]]);
        assert!(status.errors.is_empty());
        device.close().await;
    }

    #[tokio::test]
    async fn account_switch_reports_the_displayed_name() {
        let program = Program::new();
        let mut device = program.open("good");
        let (_, mut events) = device.run(plan(&[("login", &[])])).unwrap();
        let mut accounts = Vec::new();
        while let Some(event) = events.recv().await {
            if let Event::Message {
                message:
                    callback::Event {
                        kind:
                            EventKind::SubTaskExtraInfo(callback::ExtraInfo::AccountSwitch {
                                account_name: account,
                            }),
                        ..
                    },
                ..
            } = event
            {
                accounts.push(account);
            }
        }
        assert_eq!(accounts, ["login"]);
        device.close().await;
    }

    #[tokio::test]
    async fn reports_are_sent_but_not_shown() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let program = Program::new();
        let mut device = program.open("good");
        let url = format!("http://{}", server.server_addr());
        let report = from_value(json!({
            "type": "Custom", "params": {"task_names": ["report"], "params": {"url": url}}
        }))
        .unwrap();
        let mut plan = plan(&[("", &[])]);
        plan.sessions[0].tasks.push(report);
        let (_, mut events) = device.run(plan).unwrap();
        while let Some(event) = events.recv().await {
            assert!(!matches!(event, Event::Message { .. }), "{event:?}");
        }

        let answer = std::thread::spawn(move || {
            let request = server
                .recv_timeout(Duration::from_secs(10))
                .unwrap()
                .unwrap();
            std::thread::sleep(Duration::from_millis(200));
            let answered = Instant::now();
            request.respond(tiny_http::Response::empty(200)).unwrap();
            answered
        });
        device.close().await;
        let closed = Instant::now();
        assert!(answer.join().unwrap() < closed);
    }

    #[cfg(unix)]
    mod waydroid {
        use super::*;
        use crate::{
            Device, EnvError, EnvPlan,
            env::{FakeWaydroid, START_WAYDROID},
            testing::waydroid_spec,
        };

        const START: &str = "waydroid session start\n";
        const STOP: &str = "waydroid session stop\n";
        const LAUNCH: &str = "/custom path/adb connect 192.168.240.112:5555\n\
            /custom path/adb -s 192.168.240.112:5555 shell am start -W --windowingMode 4 -n \
            com.YoStarEN.Arknights/com.u8.sdk.U8UnityContext\n";
        const CLOSE: &str = "/custom path/adb connect 192.168.240.112:5555\n\
            /custom path/adb -s 192.168.240.112:5555 shell am force-stop com.YoStarEN.Arknights\n";
        const AUTO: EnvPlan = EnvPlan {
            start: true,
            stop: StopEnv::IfStarted,
        };

        fn open(program: &Program, start: &str) -> (Device, FakeWaydroid) {
            let fake = FakeWaydroid::stopped(start);
            let spec = waydroid_spec();
            let env = Environment::Waydroid(fake.waydroid.clone());
            (program.executor.lock(spec, env).unwrap(), fake)
        }

        #[test]
        fn only_waydroid_disables_maacore_startup() {
            let login = Login {
                account: Some("user".into()),
            };
            for (spec, enabled) in [(waydroid_spec(), false), (spec("good"), true)] {
                let crate::TaskParams::StartUp(params) = login_task(&login, &spec).params else {
                    unreachable!()
                };
                assert_eq!(params.start_game_enabled, Some(enabled));
                assert_eq!(params.account_name, login.account);
                assert_eq!(params.client_type.as_deref(), Some("YoStarEN"));
            }
        }

        #[tokio::test]
        async fn opens_the_game_for_each_login() {
            let program = Program::new();
            let (mut device, fake) = open(&program, START_WAYDROID);
            let mut plan = plan(&[("first", &["offline"]), ("second", &["a"])]);
            plan.environment = AUTO;
            plan.behavior.auto_reconnect = AutoReconnect::Once;
            let status = execute(&mut device, plan).await;
            assert_eq!(outcome(&status), Outcome::Succeeded, "{status:?}");
            assert_eq!(status.sessions[0].relogins, 1);
            assert_eq!(
                fake.calls(),
                format!("{START}{LAUNCH}{LAUNCH}{LAUNCH}{STOP}")
            );
            device.close().await;
        }

        #[tokio::test]
        async fn resumes_a_frozen_session_without_taking_it_over() {
            let program = Program::new();
            let fake = FakeWaydroid::running("FROZEN", "192.168.240.112");
            let env = Environment::Waydroid(fake.waydroid.clone());
            let mut device = program.executor.lock(waydroid_spec(), env).unwrap();
            let mut plan = plan(&[("login", &["fail", "a"])]);
            plan.environment = AUTO;
            plan.close_game = true;
            let status = execute(&mut device, plan).await;
            assert_eq!(states(&status), [[Succeeded, Failed, Succeeded]]);
            // Reconnecting after the failed task must not launch the game again.
            let calls = fake.calls();
            let (unfreeze, rest) = calls.split_once('\n').unwrap();
            assert!(unfreeze.ends_with("ContainerManager.Unfreeze"));
            assert_eq!(rest, format!("{LAUNCH}{CLOSE}"));
            device.close().await;
        }

        #[tokio::test]
        async fn missing_game_fails_before_connecting() {
            let program = Program::new();
            let (mut device, fake) = open(&program, START_WAYDROID);
            fake.write("missing", "");
            let mut plan = plan(&[("login", &["a"])]);
            plan.environment = AUTO;
            let status = execute(&mut device, plan).await;
            assert_eq!(states(&status), [[Skipped, Skipped]]);
            assert!(
                only_error(&status)
                    .message
                    .contains("Android did not start")
            );
            assert!(!program.calls("waydroid").contains("connect "));
            assert_eq!(fake.calls(), format!("{START}{LAUNCH}{STOP}"));
            device.close().await;
        }

        #[tokio::test]
        async fn started_and_stopped() {
            let program = Program::new();
            let (mut device, fake) = open(&program, START_WAYDROID);
            let mut plan = plan(&[("", &["a"])]);
            plan.close_game = true;
            plan.environment = AUTO;
            let status = execute(&mut device, plan.clone()).await;
            assert_eq!(outcome(&status), Outcome::Succeeded);
            assert_eq!(fake.calls(), format!("{START}{STOP}"));
            let calls = program.take_calls("waydroid");
            assert!(calls.contains(&"connect 192.168.240.112:5555".to_owned()));
            assert!(!calls.contains(&"append CloseDown".to_owned()));

            // It does not stop a session of the user, but closes the game.
            let mut keep = plan.clone();
            keep.close_game = false;
            keep.environment.stop = StopEnv::Never;
            execute(&mut device, keep).await;
            program.take_calls("waydroid");
            let status = execute(&mut device, plan.clone()).await;
            assert_eq!(outcome(&status), Outcome::Succeeded);
            assert_eq!(fake.calls(), format!("{START}{STOP}{START}{CLOSE}"));
            let calls = program.take_calls("waydroid");
            assert!(!calls.contains(&"append CloseDown".to_owned()));

            plan.environment.stop = StopEnv::Always;
            let status = execute(&mut device, plan).await;
            assert_eq!(outcome(&status), Outcome::Succeeded);
            assert_eq!(fake.calls(), format!("{START}{STOP}{START}{CLOSE}{STOP}"));
            device.close().await;
        }

        #[tokio::test]
        async fn without_sessions() {
            let program = Program::new();
            let (mut device, fake) = open(&program, START_WAYDROID);
            let mut close = plan(&[]);
            close.close_game = true;
            let mut start = plan(&[]);
            start.environment.start = true;
            let mut stop = plan(&[]);
            stop.environment.stop = StopEnv::Always;
            for (plan, calls) in [
                // There is nothing to close or stop yet.
                (&close, ""),
                (&stop, ""),
                (&start, START),
                (&start, ""),
                (&stop, STOP),
            ] {
                let before = fake.calls();
                let status = execute(&mut device, plan.clone()).await;
                assert_eq!(outcome(&status), Outcome::Succeeded);
                assert_eq!(fake.calls(), format!("{before}{calls}"));
            }
            // MaaCore was never needed.
            assert!(program.take_calls("waydroid").is_empty());

            execute(&mut device, start).await;
            fake.write("ip", "192.168.240.120");
            let status = execute(&mut device, close.clone()).await;
            assert_eq!(outcome(&status), Outcome::Succeeded);
            assert!(fake.calls().ends_with(&CLOSE.replace(".112", ".120")));
            assert!(program.take_calls("waydroid").is_empty());

            fake.write("sticky", "");
            let status = execute(&mut device, close).await;
            assert_eq!(outcome(&status), Outcome::Failed);
            assert!(only_error(&status).message.contains("force-stop"));
            device.close().await;
        }

        #[tokio::test]
        async fn stopped_after_a_failed_preparation() {
            let program = Program::new();
            let unauthorized = "echo 192.168.240.112:5555 unauthorized > adb";
            let (mut device, fake) = open(&program, &format!("{unauthorized}; {START_WAYDROID}"));
            let mut plan = plan(&[("", &["a"])]);
            plan.environment = AUTO;
            let status = execute(&mut device, plan).await;
            assert_eq!(outcome(&status), Outcome::Failed);
            assert_eq!(states(&status), [[Skipped]]);
            let error = only_error(&status);
            assert!(error.message.contains("allow USB debugging"), "{error:?}");
            assert_eq!(fake.calls(), format!("{START}{STOP}"));
            device.close().await;
        }

        #[tokio::test]
        async fn not_started_without_permission() {
            let program = Program::new();
            let (mut device, fake) = open(&program, START_WAYDROID);
            let status = execute(&mut device, plan(&[("", &["a"])])).await;
            assert_eq!(states(&status), [[Skipped]]);
            assert_eq!(
                only_error(&status).message,
                "the Waydroid session is not running"
            );

            assert!(matches!(
                device.screenshot().await,
                Err(Error::Env(EnvError::NotRunning(_)))
            ));
            assert_eq!(fake.calls(), "");
            device.close().await;
        }
    }

    #[tokio::test]
    async fn playcover_game_is_only_started_to_log_in() {
        let program = Program::new();
        let mut spec = spec("127.0.0.1:1");
        spec.device = maa_run_types::DeviceKind::PlayCover(maa_run_types::PlayTools {
            address: "127.0.0.1:1".into(),
            screencap_mode: Default::default(),
        });
        // It cannot be started, so a mistake does not open the real game.
        spec.client_type = ClientType::Bilibili;
        let mut device = program.executor.open(spec).unwrap();
        for (login, expected) in [
            ("a", "client Bilibili is not available on the App Store"),
            ("", "the PlayCover game at 127.0.0.1:1 is not running"),
        ] {
            let status = execute(&mut device, plan(&[(login, &["b"])])).await;
            assert_eq!(only_error(&status).message, expected);
        }

        let mut close = plan(&[]);
        close.close_game = true;
        let status = execute(&mut device, close).await;
        assert_eq!(outcome(&status), Outcome::Succeeded);
        device.close().await;
    }
}
