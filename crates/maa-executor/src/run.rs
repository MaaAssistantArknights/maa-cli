use std::{sync::Arc, time::Duration};

use jiff::Timestamp;
use maa_run_types::{
    RunError, RunErrorKind,
    callback::{self, EventKind},
};
use maa_task_params::{CloseDown, StartUp};
use maa_types::ClientType;
use maa_worker::{Error as WorkerError, Rejected, Task};
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::AbortHandle,
    time::{Instant, sleep_until},
};

use crate::{
    AutoReconnect, Event, Login, Outcome, Phase, RunPlan, RunStatus, SessionPlan, StopEnv,
    TaskPlan, TaskPosition, TaskState,
    control::{Control, Loaded, State},
    env::MayStart,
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
        let finished = status.wait_for(|status| status.is_finished());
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
            .send_modify(|status| Arc::make_mut(status).apply(&event));
        // Nobody may be interested.
        let _ = self.events.send(event);
    }

    fn message(&self, at: Option<TaskPosition>, message: callback::Event) {
        self.emit(Event::Message { at, message });
    }

    /// Sets the state of a task unless it has already ended.
    ///
    /// The first final state is kept: MaaCore reports a task as stopped even if it has just
    /// completed, and a login may be repeated.
    fn task(&self, at: TaskPosition, state: TaskState) {
        if !self.state(at).is_final() {
            let time = Timestamp::now();
            self.emit(Event::Task { at, state, time });
        }
    }

    fn error(&self, error: RunError) {
        self.emit(Event::Error(error));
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
        let kind = match error {
            Error::Worker(WorkerError::Rejected(
                Rejected::ConnectFailed(_) | Rejected::NotConnected,
            )) => RunErrorKind::Connection,
            Error::Worker(WorkerError::Lost(_)) => RunErrorKind::Worker,
            _ => RunErrorKind::Prepare,
        };
        Self::Failed(RunError::new(None, kind, describe(&error)))
    }
}

/// The result of a task after which the run can go on.
#[derive(Debug)]
enum End {
    Succeeded,
    Failed(RunError),
    /// The game has gone offline.
    ///
    /// The status still tells that the task is running, so that it can be continued, unless MaaCore
    /// was lost as well.
    Offline,
}

impl Execution {
    /// Executes the whole plan and returns the outcome.
    async fn execute(&mut self, plan: &RunPlan) -> Outcome {
        let mut result = self.sessions(plan).await;
        if !matches!(result, Err(Stop::Cancelled)) {
            if let Err(Stop::Failed(error)) = result {
                self.progress.error(error);
            }
            result = self.finish(plan).await;
        }
        let cancelled = match result {
            Ok(()) => false,
            Err(Stop::Cancelled) => true,
            Err(Stop::Failed(mut error)) => {
                error.kind = RunErrorKind::Cleanup;
                self.progress.error(error);
                false
            }
        };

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
        let client_type = self.control.spec.client_type;
        let login = session
            .login
            .as_ref()
            .map(|login| login_task(login, client_type));
        if let Some(login) = &login {
            match self.task(plan, Some(at(0)), login).await? {
                End::Succeeded => {}
                End::Failed(mut error) => {
                    if error.kind == RunErrorKind::Task {
                        error.kind = RunErrorKind::Login;
                    }
                    error.message = format!("login failed: {}", error.message);
                    self.progress.error(error);
                    return Ok(());
                }
                End::Offline => {
                    self.progress.error(RunError::new(
                        Some(at(0)),
                        RunErrorKind::Offline,
                        "the game went offline during login",
                    ));
                    return Ok(());
                }
            }
        }

        let mut may_log_in = plan.behavior.auto_reconnect != AutoReconnect::Never;
        let mut interrupted = None;
        for (at, task) in (usize::from(login.is_some())..).map(at).zip(&session.tasks) {
            let mut next = Rest::Task(task.clone());
            while let Rest::Task(task_or_rest) = next {
                if let Some(previous) = interrupted.take() {
                    let login = login.as_ref().filter(|_| may_log_in);
                    may_log_in = plan.behavior.auto_reconnect == AutoReconnect::Always;
                    if !self.log_in_again(plan, previous, login).await? {
                        return Ok(());
                    }
                }
                match self.task(plan, Some(at), &task_or_rest).await? {
                    End::Succeeded => break,
                    End::Failed(error) => {
                        self.progress.error(error);
                        break;
                    }
                    End::Offline => {
                        interrupted = Some(at);
                        next = self.rest(at, task);
                    }
                }
            }
        }
        Ok(())
    }

    /// Repeats the login after the game has gone offline.
    ///
    /// Returns whether the remaining tasks of the session can be executed.
    async fn log_in_again(
        &mut self,
        plan: &RunPlan,
        interrupted: TaskPosition,
        login: Option<&TaskPlan>,
    ) -> Result<bool, Stop> {
        let Some(login) = login else {
            self.progress.error(RunError::new(
                Some(interrupted),
                RunErrorKind::Offline,
                "the game went offline",
            ));
            return Ok(false);
        };
        let at = TaskPosition {
            session: interrupted.session,
            task: 0,
        };
        let failed = |reason: &str| {
            RunError::new(
                Some(interrupted),
                RunErrorKind::Reconnect,
                format!("failed to log in again: {reason}"),
            )
        };
        match self.task(plan, Some(at), login).await {
            Ok(End::Succeeded) => {
                self.progress.emit(Event::LoggedInAgain {
                    session: interrupted.session,
                });
                return Ok(true);
            }
            Ok(End::Failed(error)) => self.progress.error(failed(&error.message)),
            Ok(End::Offline) => self.progress.error(failed("the game went offline again")),
            Err(Stop::Failed(error)) => return Err(Stop::Failed(failed(&error.message))),
            Err(Stop::Cancelled) => return Err(Stop::Cancelled),
        }
        Ok(false)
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
                self.progress.error(RunError::new(
                    Some(at),
                    RunErrorKind::Offline,
                    format!(
                        "the game went offline, and this {} task cannot be continued",
                        task.params.kind(),
                    ),
                ));
            }
        }
        rest
    }

    /// Finds mistakes in the plan before the device is touched.
    async fn check(&mut self, plan: &RunPlan) -> Result<(), Stop> {
        let client_type = self.control.spec.client_type;
        let mut core_tasks = Vec::new();
        for session in &plan.sessions {
            if let Some(login) = &session.login {
                core_tasks.push(core_task(&login_task(login, client_type))?);
            }
            for task in &session.tasks {
                core_tasks.push(core_task(task)?);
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
                    RunErrorKind::Prepare,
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

    /// Executes a task.
    ///
    /// Without a position, the task is not part of the status. An error means that no other task
    /// can be executed.
    async fn task(
        &mut self,
        plan: &RunPlan,
        at: Option<TaskPosition>,
        task: &TaskPlan,
    ) -> Result<End, Stop> {
        let core_task = core_task(task)?;
        let start_game = at.is_some_and(|at| plan.sessions[at.session].login.is_some());
        // If this is cancelled, the task was not started. Afterwards, it has to be stopped.
        let mut loaded = self.ready(plan, start_game).await.map_err(|mut stop| {
            if let Stop::Failed(error) = &mut stop {
                error.at = at;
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
            let kind = match error {
                WorkerError::Rejected(Rejected::NotConnected) => RunErrorKind::Connection,
                WorkerError::Rejected(_) => RunErrorKind::Task,
                WorkerError::Lost(_) => RunErrorKind::Worker,
            };
            return Ok(End::Failed(RunError::new(at, kind, describe(&error))));
        }
        self.follow(loaded, at).await
    }

    /// Records what happens until the task has ended, and stops it if necessary.
    async fn follow(&mut self, mut loaded: Loaded, at: Option<TaskPosition>) -> Result<End, Stop> {
        let mut attempt = Attempt {
            at,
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
                        self.message(&mut attempt, message);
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
                            break Some(RunError::new(at, RunErrorKind::Connection, "the connection to the device was lost"));
                        }
                        break None;
                    }
                    None => break Some(RunError::new(at, RunErrorKind::Worker, describe(&loaded.worker.kill().await))),
                },
                () = cancellation(&mut self.cancelled), if !cancelled => cancelled = true,
                () = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                    loaded.worker.kill().await;
                    break Some(RunError::new(at, RunErrorKind::Worker, format!("the task did not stop within {STOP_LIMIT:?}")));
                }
            }
        };
        if let Some(error) = failure {
            attempt.set(&self.progress, TaskState::Unknown);
            if !cancelled && !attempt.offline {
                return Ok(End::Failed(error));
            }
            self.progress.error(error);
        }
        if cancelled {
            Err(Stop::Cancelled)
        } else if attempt.offline {
            Ok(End::Offline)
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
            Ok(End::Failed(RunError::new(at, RunErrorKind::Task, reason)))
        }
    }

    /// Returns a connected worker, and prepares the device again if anything went wrong since the
    /// last time.
    async fn ready(&mut self, plan: &RunPlan, start_game: bool) -> Result<Loaded, Stop> {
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

    /// Publishes the observation before any resulting change of task state.
    fn message(&self, attempt: &mut Attempt, message: callback::Event) {
        let of_task = message.task_id.is_some();
        let state = match &message.kind {
            EventKind::TaskChainStart => Some(TaskState::Running),
            EventKind::TaskChainCompleted => Some(TaskState::Succeeded),
            EventKind::SubTaskError(_) if of_task && !attempt.state.is_final() => {
                if let Some(hint) = subtask_hint(&message) {
                    attempt.failure = Some(hint);
                }
                None
            }
            EventKind::TaskChainError { error } => {
                if of_task
                    && !attempt.state.is_final()
                    && let Some(reason) = error.iter().chain(&message.why).find(|s| !s.is_empty())
                {
                    attempt.failure = Some(reason.clone());
                }
                Some(TaskState::Failed)
            }
            EventKind::TaskChainStopped => Some(TaskState::Stopped),
            EventKind::ConnectionInfo(info) => {
                attempt.disconnected |= info.lost();
                None
            }
            _ => None,
        };
        attempt.offline |= message.is_game_offline();
        self.progress
            .message(attempt.at.filter(|_| of_task), message);
        // MaaCore reports a task as completed even if the game has gone offline.
        if of_task
            && !attempt.offline
            && let Some(state) = state
        {
            attempt.set(&self.progress, state);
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

        // Without a connection the game cannot be closed, and that error is already known.
        if !plan.close_game || !prepared {
            return Ok(());
        }
        if !until_cancelled(&mut self.cancelled, self.control.refresh_environment()).await?? {
            return Ok(());
        }
        self.progress.emit(Event::Phase(Phase::Finishing));
        let client_type = self.control.spec.client_type;
        let close = TaskPlan {
            name: None,
            params: CloseDown {
                client_type: Some(client_type.to_str().to_owned()),
                ..Default::default()
            }
            .into(),
        };
        match self.task(plan, None, &close).await? {
            End::Succeeded => Ok(()),
            End::Failed(error) => Err(Stop::Failed(RunError::new(
                None,
                RunErrorKind::Cleanup,
                format!("failed to close the game: {}", error.message),
            ))),
            End::Offline => Err(Stop::Failed(RunError::new(
                None,
                RunErrorKind::Cleanup,
                "the game went offline during shutdown",
            ))),
        }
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

/// Returns the task that starts the game of this client and logs in.
fn login_task(login: &Login, client_type: ClientType) -> TaskPlan {
    TaskPlan {
        name: None,
        params: StartUp {
            start_game_enabled: Some(true),
            client_type: Some(client_type.to_str().to_owned()),
            account_name: login.account.clone(),
            ..Default::default()
        }
        .into(),
    }
}

fn core_task(task: &TaskPlan) -> Result<Task, Stop> {
    Task::new(task.params.kind(), &task.params.as_params()).map_err(|error| {
        Stop::Failed(RunError::new(
            None,
            RunErrorKind::Prepare,
            error.to_string(),
        ))
    })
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
    use maa_types::TaskType;

    use super::{TaskState::*, *};
    use crate::testing::{
        Program, cancel, execute, outcome, plan, spec, states, task, wait_for_task, wait_until,
    };

    fn preparations(mut calls: Vec<String>) -> Vec<String> {
        calls.retain(|call| {
            ["load", "connect", "screencap"].contains(&call.split(' ').next().unwrap())
        });
        calls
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
        for (failing, expected, kind, message, calls) in [
            (
                ("fail", &["a"][..]),
                &[Failed, Skipped][..],
                RunErrorKind::Login,
                "login failed",
                &["load", "connect good"][..],
            ),
            (
                ("a", &["fail", "b"]),
                &[Succeeded, Failed, Succeeded],
                RunErrorKind::Task,
                "without a reason",
                &["screencap"],
            ),
            (
                ("a", &["disconnect", "b"]),
                &[Succeeded, Stopped, Succeeded],
                RunErrorKind::Connection,
                "the connection to the device was lost",
                &["screencap"],
            ),
            (
                ("a", &["crash", "b"]),
                &[Succeeded, Unknown, Succeeded],
                RunErrorKind::Worker,
                "The MaaCore process has ended",
                &["screencap"],
            ),
            (
                ("a", &["disconnect+stuck", "b"]),
                &[Succeeded, Unknown, Succeeded],
                RunErrorKind::Worker,
                "the task did not stop within",
                &["screencap"],
            ),
        ] {
            let status = execute(&mut device, plan(&[failing, ("", &["c"])])).await;
            assert_eq!(outcome(&status), Outcome::Failed);
            assert_eq!(states(&status), [expected, &[Succeeded]]);
            let error = only_error(&status);
            assert_eq!(error.kind, kind);
            let task = usize::from(expected[0] == Succeeded);
            assert_eq!(error.at, Some(TaskPosition { session: 0, task }));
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
        assert_eq!(error.kind, RunErrorKind::Connection);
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
        assert_eq!(only_error(&status).kind, RunErrorKind::Connection);
        assert_eq!(only_error(&status).message, "The device is not connected");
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
        assert_eq!(
            error.at,
            Some(TaskPosition {
                session: 1,
                task: 2
            })
        );
        assert_eq!(error.kind, RunErrorKind::Prepare);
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
        assert_eq!(only_error(&status).kind, RunErrorKind::Cleanup);
        assert!(
            only_error(&status)
                .message
                .contains("failed to close the game")
        );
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
                Some((RunErrorKind::Offline, 1)),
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
                Some((RunErrorKind::Offline, 2)),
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
                Some((RunErrorKind::Reconnect, 1)),
            ),
            (
                "without_login",
                Always,
                "",
                &["offline", "a"],
                &[Failed, Skipped],
                0,
                Some((RunErrorKind::Offline, 0)),
            ),
            (
                "during_login",
                Always,
                "offline",
                &["a"],
                &[Failed, Skipped],
                0,
                Some((RunErrorKind::Offline, 0)),
            ),
        ] {
            let mut device = program.open(address);
            let mut both = plan(&[(login, tasks), ("", &["b"])]);
            both.behavior.auto_reconnect = option;
            let status = execute(&mut device, both).await;
            assert_eq!(states(&status), [expected, &[Succeeded]], "{address}");
            assert_eq!(status.sessions[0].relogins, relogins, "{address}");
            assert_eq!(status.sessions[1].relogins, 0, "{address}");
            if let Some((kind, task)) = error {
                let recorded = only_error(&status);
                assert_eq!(recorded.kind, kind, "{address}");
                assert_eq!(
                    recorded.at,
                    Some(TaskPosition { session: 0, task }),
                    "{address}"
                );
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
        let [first, second] = &status.errors[..] else {
            panic!("unexpected errors: {:?}", status.errors);
        };
        assert_eq!(first.kind, RunErrorKind::Task);
        assert_eq!(
            first.at,
            Some(TaskPosition {
                session: 0,
                task: 0
            })
        );
        assert_eq!(second.kind, RunErrorKind::Reconnect);
        assert_eq!(
            second.at,
            Some(TaskPosition {
                session: 1,
                task: 1
            })
        );
        device.close().await;
    }

    #[tokio::test]
    async fn continue_with_the_rest() {
        let program = Program::new();
        let mut device = program.open("good");
        let mut plan = plan(&[("login", &["a", "offline", "b"])]);
        plan.behavior.auto_reconnect = AutoReconnect::Once;
        let crate::TaskParams::Fight(fight) = &mut plan.sessions[0].tasks[1].params else {
            unreachable!();
        };
        fight.times = Some(10.try_into().unwrap());
        let (run, mut events) = device.run(plan).unwrap();
        let mut started = Vec::new();
        while let Some(event) = events.recv().await {
            if let Event::Message {
                at,
                message:
                    callback::Event {
                        kind: EventKind::TaskChainStart,
                        ..
                    },
            } = event
            {
                started.push(at.unwrap().task);
            }
        }
        assert_eq!(outcome(&run.status()), Outcome::Succeeded);
        assert_eq!(started, [0, 1, 2, 0, 2, 3]);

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
            interrupted.params = crate::TaskParams::from_params(
                kind,
                [
                    ("name".to_owned(), "offline".into()),
                    ("times".to_owned(), times.into()),
                ]
                .into_iter()
                .collect(),
            )
            .unwrap();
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
        while !matches!(events.recv().await.unwrap(), Event::Message { message, .. } if message.is_game_offline())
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
        let mut report = task("report");
        let url = format!("http://{}", server.server_addr());
        let crate::TaskParams::Custom(params) = &mut report.params else {
            unreachable!();
        };
        params.extra.insert("url".to_owned(), url.into());
        let mut plan = plan(&[("", &[])]);
        plan.sessions[0].tasks.push(report);
        let (_, mut events) = device.run(plan).unwrap();
        while let Some(event) = events.recv().await {
            if let Event::Message { message, .. } = event {
                assert!(matches!(
                    message.kind,
                    EventKind::TaskChainStart
                        | EventKind::TaskChainCompleted
                        | EventKind::AllTasksCompleted { .. }
                ));
            }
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
            env::{Environment, FakeWaydroid, START_WAYDROID},
            testing::waydroid_spec,
        };

        const START: &str = "waydroid session start\n";
        const STOP: &str = "waydroid session stop\n";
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
            assert_eq!(fake.calls(), format!("{START}{STOP}{START}"));
            let calls = program.take_calls("waydroid");
            assert!(calls.contains(&"append CloseDown".to_owned()));

            plan.environment.stop = StopEnv::Always;
            let status = execute(&mut device, plan).await;
            assert_eq!(outcome(&status), Outcome::Succeeded);
            assert_eq!(fake.calls(), format!("{START}{STOP}{START}{STOP}"));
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
            let status = execute(&mut device, close).await;
            assert_eq!(outcome(&status), Outcome::Succeeded);
            let calls = program.take_calls("waydroid");
            assert!(calls.contains(&"append CloseDown".to_owned()));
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
