//! Executes plans on one device.

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use log::{debug, info};
use maa_types::{
    MessageKind, TaskType,
    primitive::{AsstAsyncCallId, AsstTaskId},
};
use maa_worker::{
    CallError, Callback, Connection, CoreSpec, Error as WorkerError, InstanceOptions,
};
use serde_json::{Map, Value};

use crate::{
    DeviceSpec, Finish, RunPlan, RunState, TaskPlan, TaskPosition, TaskState, env::EnvError,
    run::Run,
};

/// The calls to MaaCore that the executor needs, see [`maa_worker::Worker`].
pub trait Core {
    fn is_alive(&mut self) -> bool;
    /// Returns false if another process uses the device.
    fn lock_device(&mut self, path: &Path) -> Result<bool, WorkerError>;
    fn create_instance(&mut self, options: InstanceOptions) -> Result<(), WorkerError>;
    fn append_task(
        &mut self,
        task_type: TaskType,
        params: Map<String, Value>,
    ) -> Result<AsstTaskId, WorkerError>;
    fn connect(&mut self, connection: Connection) -> Result<AsstAsyncCallId, WorkerError>;
    fn screencap(&mut self) -> Result<AsstAsyncCallId, WorkerError>;
    fn click(&mut self, x: i32, y: i32) -> Result<AsstAsyncCallId, WorkerError>;
    fn image(&mut self) -> Result<Option<Vec<u8>>, WorkerError>;
    fn start(&mut self) -> Result<(), WorkerError>;
    fn stop(&mut self) -> Result<(), WorkerError>;
    fn running(&mut self) -> Result<bool, WorkerError>;
    fn next_callback(&mut self, timeout: Duration) -> Result<Option<Callback>, WorkerError>;
}

/// The external environment of a device, see [`crate::env::Environment`].
pub trait Env {
    /// Returns whether this call started it.
    fn ensure_running(&self, start: bool, cancelled: &AtomicBool) -> Result<bool, EnvError>;
    fn connection(&self) -> Result<Connection, EnvError>;
    fn stop(&self) -> Result<(), EnvError>;
}

/// Everything outside of this process that the executor uses.
pub trait Backend: Clone + Send + Sync + 'static {
    type Core: Core;
    type Env: Env;

    fn launch(&self, spec: &CoreSpec) -> Result<Self::Core, WorkerError>;
    /// End a worker that is not running any tasks.
    fn shutdown(&self, core: Self::Core);
    fn environment(&self, spec: &DeviceSpec) -> Self::Env;
    /// Send a report in the background.
    fn report(&self, details: Value);
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// How long to wait for the next callback before looking at anything else.
    pub poll: Duration,
    /// Between two attempts to lock a device that another process uses.
    pub retry_lock: Duration,
    pub connect: Duration,
    /// A screenshot or a click.
    pub call: Duration,
    /// From asking the tasks to stop until they have stopped.
    pub stop: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            poll: Duration::from_millis(100),
            retry_lock: Duration::from_secs(1),
            connect: Duration::from_secs(120),
            call: Duration::from_secs(30),
            stop: Duration::from_secs(60),
        }
    }
}

/// Why something could not be completed.
#[derive(Debug, thiserror::Error)]
pub enum ExecuteError {
    #[error("Cancelled")]
    Cancelled,
    #[error("The device is used by another process")]
    DeviceInUse,
    #[error("Invalid parameters for {position}: {error}")]
    InvalidParams { position: String, error: CallError },
    #[error("Failed to connect to {0}")]
    Connect(String),
    #[error("Lost the connection to the device")]
    ConnectionLost,
    #[error("The game went offline")]
    GameOffline,
    #[error("The device did not respond within {0:?}")]
    Unresponsive(Duration),
    #[error("MaaCore returned no image")]
    NoImage,
    #[error("MaaCore failed to click")]
    Click,
    #[error(transparent)]
    Env(EnvError),
    #[error(transparent)]
    Worker(#[from] WorkerError),
}

impl From<EnvError> for ExecuteError {
    fn from(error: EnvError) -> Self {
        match error {
            EnvError::Cancelled => Self::Cancelled,
            error => Self::Env(error),
        }
    }
}

type Result<T, E = ExecuteError> = std::result::Result<T, E>;

/// Executes plans on one device and keeps the worker with its connection between them.
pub struct Executor<B: Backend> {
    backend: B,
    limits: Limits,
    lock: PathBuf,
    while_running: WhileRunning<B::Core>,
    worker: Option<Loaded<B::Core>>,
}

type WhileRunning<C> = Box<dyn Fn(&mut C) + Send>;

struct Loaded<C> {
    spec: CoreSpec,
    core: C,
    instance: Option<Instance>,
}

struct Instance {
    options: InstanceOptions,
    /// `None` if there is no connection, or it is known to be broken.
    connection: Option<Connection>,
    /// MaaCore does not return the last frame while it tries to reconnect, which can take minutes.
    reconnecting: bool,
}

/// Receives the callbacks that arrive while the executor waits for MaaCore.
struct Observer<'a> {
    run: Option<&'a Run>,
    cancelled: &'a AtomicBool,
}

impl<'a> Observer<'a> {
    fn new(run: &'a Run) -> Self {
        Self {
            run: Some(run),
            cancelled: run.cancelled(),
        }
    }

    fn check_cancelled(&self) -> Result<()> {
        if self.cancelled.load(Ordering::Relaxed) {
            Err(ExecuteError::Cancelled)
        } else {
            Ok(())
        }
    }
}

impl<B: Backend> Executor<B> {
    /// `lock` is the file that is locked while the worker controls the device. `while_running` is
    /// called again and again during a run, for requests that cannot wait until it ends.
    pub fn new(
        backend: B,
        limits: Limits,
        lock: PathBuf,
        while_running: impl Fn(&mut B::Core) + Send + 'static,
    ) -> Self {
        Self {
            backend,
            limits,
            lock,
            while_running: Box::new(while_running),
            worker: None,
        }
    }

    /// End the worker, and with it the connection and the locks on the device and the files.
    pub fn release(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.backend.shutdown(worker.core);
        }
    }

    /// Kill a worker that may be in the middle of something.
    fn discard(&mut self) {
        self.worker = None;
    }

    /// Execute a plan and record everything that happens in `run`, including errors. The caller
    /// finishes `run`.
    ///
    /// If another process uses the device, wait for it or fail, depending on `wait_for_device`.
    pub fn execute(&mut self, spec: &DeviceSpec, plan: &RunPlan, wait_for_device: bool, run: &Run) {
        let env = self.backend.environment(spec);
        let mut started = None;
        let result = self.run_sessions(spec, plan, wait_for_device, &env, &mut started, run);
        self.record(result, run);

        // Without a running environment there is nothing to clean up, and a cancelled run leaves
        // everything as it is.
        if let Some(started) = started
            && !run.cancelled().load(Ordering::Relaxed)
        {
            let result = self.finish(spec, plan.finish, started, &env, run);
            self.record(result, run);
        }
    }

    fn record(&mut self, result: Result<()>, run: &Run) {
        let Err(error) = result else { return };
        if matches!(
            error,
            ExecuteError::Worker(_) | ExecuteError::Unresponsive(_)
        ) {
            // Nobody knows what MaaCore is doing now, and it may still have tasks.
            self.discard();
        }
        if !matches!(error, ExecuteError::Cancelled) {
            let message = describe(&error);
            run.update(|tracker| [tracker.add_error(message)]);
        }
    }

    fn run_sessions(
        &mut self,
        spec: &DeviceSpec,
        plan: &RunPlan,
        wait_for_device: bool,
        env: &B::Env,
        started: &mut Option<bool>,
        run: &Run,
    ) -> Result<()> {
        let observer = Observer::new(run);
        observer.check_cancelled()?;
        self.load(&spec.core)?;
        self.lock_device(wait_for_device, &observer)?;

        run.update(|tracker| [tracker.set_state(RunState::Preparing)]);
        self.prepare_instance(&spec.instance)?;
        self.check_params(plan)?;
        match self.prepare_device(env, plan.start_env, started, &observer) {
            // There is no game to close.
            Err(ExecuteError::Env(EnvError::NotRunning(_))) if only_closes_the_game(plan) => {
                run.update(|tracker| tracker.succeed_all());
                return Ok(());
            }
            result => result?,
        }

        run.update(|tracker| [tracker.set_state(RunState::Running)]);
        for (session, plan) in plan.sessions.iter().enumerate() {
            if let Some(setup) = &plan.setup {
                let position = TaskPosition::Setup { session };
                self.run_round(spec, &[(position, setup)], run)?;
                if run.task_state(position) != Some(TaskState::Succeeded) {
                    continue;
                }
            }
            let tasks: Vec<_> = plan
                .tasks
                .iter()
                .enumerate()
                .map(|(index, task)| (TaskPosition::Task { session, index }, task))
                .collect();
            self.run_round(spec, &tasks, run)?;
        }
        Ok(())
    }

    /// Close the game or stop the environment.
    fn finish(
        &mut self,
        spec: &DeviceSpec,
        finish: Finish,
        started: bool,
        env: &B::Env,
        run: &Run,
    ) -> Result<()> {
        let stop_env = match finish {
            Finish::KeepRunning => return Ok(()),
            Finish::CloseGame => false,
            Finish::StopEnv => true,
            Finish::StopEnvIfStarted => started,
        };

        if stop_env {
            run.update(|tracker| [tracker.set_state(RunState::Finishing)]);
            run.update(|tracker| tracker.set_finish(TaskState::Running));
            let result = self.stop_env(env);
            let state = if result.is_ok() {
                TaskState::Succeeded
            } else {
                TaskState::Failed
            };
            run.update(|tracker| tracker.set_finish(state));
            return result;
        }

        if !self.is_connected() {
            debug!("The game is not closed because the device is not connected");
            return Ok(());
        }
        run.update(|tracker| [tracker.set_state(RunState::Finishing)]);
        let client_type = spec.instance.client_type.unwrap_or_default();
        let close_down = TaskPlan {
            name: None,
            task_type: TaskType::CloseDown,
            params: [("client_type".to_owned(), client_type.to_str().into())]
                .into_iter()
                .collect(),
        };
        self.run_round(spec, &[(TaskPosition::Finish, &close_down)], run)
    }

    /// Take a new screenshot while no tasks are running, as a PNG file.
    pub fn screenshot(&mut self, spec: &DeviceSpec, cancelled: &AtomicBool) -> Result<Vec<u8>> {
        self.idle_call(spec, cancelled, |executor, observer| {
            let id = executor.core().screencap()?;
            if !executor.wait_for_call(id, executor.limits.call, observer)? {
                return Err(ExecuteError::NoImage);
            }
            last_frame(executor.core())
        })
    }

    /// Click while no tasks are running.
    pub fn click(
        &mut self,
        spec: &DeviceSpec,
        x: i32,
        y: i32,
        cancelled: &AtomicBool,
    ) -> Result<()> {
        self.idle_call(spec, cancelled, |executor, observer| {
            let id = executor.core().click(x, y)?;
            if executor.wait_for_call(id, executor.limits.call, observer)? {
                Ok(())
            } else {
                Err(ExecuteError::Click)
            }
        })
    }

    /// Start the environment if it is not running.
    pub fn start_env(&mut self, spec: &DeviceSpec, cancelled: &AtomicBool) -> Result<()> {
        self.with_device(spec, cancelled, |executor, _| {
            let env = executor.backend.environment(spec);
            if env.ensure_running(true, cancelled)? {
                executor.forget_connection();
            }
            Ok(())
        })
    }

    /// Stop the environment if it is running.
    pub fn stop_env_of(&mut self, spec: &DeviceSpec, cancelled: &AtomicBool) -> Result<()> {
        self.with_device(spec, cancelled, |executor, _| {
            let env = executor.backend.environment(spec);
            executor.stop_env(&env)
        })
    }

    fn idle_call<T>(
        &mut self,
        spec: &DeviceSpec,
        cancelled: &AtomicBool,
        call: impl FnOnce(&mut Self, &Observer) -> Result<T>,
    ) -> Result<T> {
        self.with_device(spec, cancelled, |executor, observer| {
            let env = executor.backend.environment(spec);
            executor.prepare_instance(&spec.instance)?;
            executor.prepare_device(&env, false, &mut None, observer)?;
            call(executor, observer)
        })
    }

    fn with_device<T>(
        &mut self,
        spec: &DeviceSpec,
        cancelled: &AtomicBool,
        call: impl FnOnce(&mut Self, &Observer) -> Result<T>,
    ) -> Result<T> {
        let observer = Observer {
            run: None,
            cancelled,
        };
        let result = self
            .load(&spec.core)
            .and_then(|()| self.lock_device(false, &observer))
            .and_then(|()| call(self, &observer));
        if matches!(
            result,
            Err(ExecuteError::Worker(_) | ExecuteError::Unresponsive(_))
        ) {
            self.discard();
        }
        result
    }

    /// Make sure the worker has loaded exactly the given files and settings.
    fn load(&mut self, spec: &CoreSpec) -> Result<()> {
        if self
            .worker
            .as_mut()
            .is_some_and(|worker| worker.spec == *spec && worker.core.is_alive())
        {
            return Ok(());
        }
        // The old worker holds the lock on the device.
        if self
            .worker
            .as_mut()
            .is_some_and(|worker| worker.core.is_alive())
        {
            self.release();
        }
        self.discard();
        self.worker = Some(Loaded {
            spec: spec.clone(),
            core: self.backend.launch(spec)?,
            instance: None,
        });
        Ok(())
    }

    fn lock_device(&mut self, wait: bool, observer: &Observer) -> Result<()> {
        let mut waiting = false;
        loop {
            let lock = self.lock.clone();
            if self.core().lock_device(&lock)? {
                return Ok(());
            }
            if !wait {
                return Err(ExecuteError::DeviceInUse);
            }
            if !std::mem::replace(&mut waiting, true) {
                info!("Waiting for another process to release the device");
            }
            let deadline = Instant::now() + self.limits.retry_lock;
            while Instant::now() < deadline {
                observer.check_cancelled()?;
                thread::sleep(self.limits.poll.min(self.limits.retry_lock));
            }
        }
    }

    fn prepare_instance(&mut self, options: &InstanceOptions) -> Result<()> {
        let worker = self.worker();
        if worker
            .instance
            .as_ref()
            .is_none_or(|instance| instance.options != *options)
        {
            worker.instance = None;
            worker.core.create_instance(options.clone())?;
            worker.instance = Some(Instance {
                options: options.clone(),
                connection: None,
                reconnecting: false,
            });
        }
        // Callbacks of an earlier instance arrive before the reply to `create_instance`. Their
        // task IDs would be mistaken for those of the new instance.
        while let Some(callback) = self.core().next_callback(Duration::ZERO)? {
            self.handle_callback(callback, None);
        }
        Ok(())
    }

    /// Let MaaCore check the parameters of all tasks before touching the device.
    fn check_params(&mut self, plan: &RunPlan) -> Result<()> {
        let core = self.core();
        let mut result = Ok(());
        'sessions: for (index, session) in plan.sessions.iter().enumerate() {
            let setup = session.setup.iter().map(|task| (None, task));
            let tasks = session.tasks.iter().enumerate();
            for (task_index, task) in setup.chain(tasks.map(|(i, task)| (Some(i), task))) {
                match core.append_task(task.task_type, task.params.clone()) {
                    Ok(_) => {}
                    Err(WorkerError::Call(error)) => {
                        let position = describe_position(index, task_index, task);
                        result = Err(ExecuteError::InvalidParams { position, error });
                        break 'sessions;
                    }
                    Err(error) => return Err(error.into()),
                }
            }
        }
        // Nothing has been started, so this only removes the tasks.
        core.stop()?;
        result
    }

    /// Start the environment if allowed, and connect to the device.
    fn prepare_device(
        &mut self,
        env: &B::Env,
        start: bool,
        started: &mut Option<bool>,
        observer: &Observer,
    ) -> Result<()> {
        let started_now = env.ensure_running(start, observer.cancelled)?;
        *started = Some(started_now);
        if started_now {
            self.forget_connection();
        }
        observer.check_cancelled()?;
        self.connect(env.connection()?, observer)
    }

    fn connect(&mut self, connection: Connection, observer: &Observer) -> Result<()> {
        if self
            .instance()
            .is_some_and(|instance| instance.connection.as_ref() == Some(&connection))
        {
            // MaaCore only remembers that the last attempt succeeded. The device may be gone.
            let id = self.core().screencap()?;
            if self.wait_for_call(id, self.limits.call, observer)? {
                return Ok(());
            }
            debug!("The previous connection no longer works");
        }

        self.forget_connection();
        let address = connection.address.clone();
        let id = self.core().connect(connection.clone())?;
        if !self.wait_for_call(id, self.limits.connect, observer)? {
            return Err(ExecuteError::Connect(address));
        }
        if let Some(instance) = self.instance() {
            instance.connection = Some(connection);
        }
        Ok(())
    }

    fn forget_connection(&mut self) {
        if let Some(instance) = self.instance() {
            instance.connection = None;
        }
    }

    fn is_connected(&mut self) -> bool {
        self.instance()
            .is_some_and(|instance| instance.connection.is_some())
    }

    fn stop_env(&mut self, env: &B::Env) -> Result<()> {
        self.forget_connection();
        Ok(env.stop()?)
    }

    /// Wait for the result of an asynchronous call.
    ///
    /// MaaCore cannot cancel the call, so the worker is discarded if waiting ends early.
    fn wait_for_call(
        &mut self,
        id: AsstAsyncCallId,
        limit: Duration,
        observer: &Observer,
    ) -> Result<bool> {
        let deadline = Instant::now() + limit;
        loop {
            let poll = self.limits.poll;
            if let Some(callback) = self.core().next_callback(poll)? {
                if let Some(result) = call_result(&callback, id) {
                    return Ok(result);
                }
                self.handle_callback(callback, observer.run);
            }
            if let Err(error) = observer.check_cancelled() {
                self.discard();
                return Err(error);
            }
            if Instant::now() >= deadline {
                return Err(ExecuteError::Unresponsive(limit));
            }
        }
    }

    /// Execute some tasks together and wait until MaaCore has stopped and reported how they ended.
    fn run_round(
        &mut self,
        spec: &DeviceSpec,
        tasks: &[(TaskPosition, &TaskPlan)],
        run: &Run,
    ) -> Result<()> {
        let observer = Observer::new(run);
        observer.check_cancelled()?;
        if tasks.is_empty() {
            return Ok(());
        }
        if !self.is_connected() {
            return Err(ExecuteError::ConnectionLost);
        }

        for (position, task) in tasks {
            let id = self
                .core()
                .append_task(task.task_type, task.params.clone())?;
            run.update(|tracker| {
                tracker.add_task(id, *position);
                None
            });
        }
        self.core().start()?;

        // Why the tasks were asked to stop, and since when.
        let mut stopping: Option<(ExecuteError, Instant)> = None;
        let mut offline = false;
        let mut last_call = None;
        loop {
            if stopping.is_none() {
                let reason = if offline {
                    Err(ExecuteError::GameOffline)
                } else {
                    observer.check_cancelled()
                };
                if let Err(reason) = reason {
                    self.core().stop()?;
                    stopping = Some((reason, Instant::now()));
                }
            }

            let poll = self.limits.poll;
            let callback = self.core().next_callback(poll)?;
            let idle = callback.is_none();
            if let Some(callback) = callback {
                if last_call.is_some_and(|(id, _)| call_result(&callback, id).is_some()) {
                    run.update(|tracker| {
                        tracker.settle_round();
                        None
                    });
                }
                offline |= !spec.auto_reconnect && is_game_offline(&callback);
                self.handle_callback(callback, Some(run));
            }

            if (idle || run.round_ended()) && !self.core().running()? {
                if run.round_ended() {
                    break;
                }
                // The tasks have stopped, but their last callbacks may still be on the way, or
                // there are none because the tasks were stopped before they began. MaaCore
                // delivers all callbacks in order, so the one of a new call comes after them.
                if last_call.is_none() {
                    last_call = Some((self.core().screencap()?, Instant::now()));
                }
            }

            let since = last_call
                .map(|(_, since)| since)
                .or(stopping.as_ref().map(|(_, since)| *since));
            if since.is_some_and(|since| since.elapsed() >= self.limits.stop) {
                return Err(ExecuteError::Unresponsive(self.limits.stop));
            }

            if let Some(worker) = &mut self.worker
                && worker
                    .instance
                    .as_ref()
                    .is_some_and(|instance| !instance.reconnecting)
            {
                (self.while_running)(&mut worker.core);
            }
        }
        run.update(|tracker| tracker.end_round());

        if let Some((reason, _)) = stopping {
            return Err(reason);
        }
        // Closing the game may close the connection as well, which is not an error.
        let succeeded = tasks
            .iter()
            .all(|(position, _)| run.task_state(*position) == Some(TaskState::Succeeded));
        if succeeded || self.is_connected() {
            Ok(())
        } else {
            Err(ExecuteError::ConnectionLost)
        }
    }

    fn handle_callback(&mut self, callback: Callback, run: Option<&Run>) {
        if callback.kind == MessageKind::ConnectionInfo
            && let Some(instance) = self.instance()
        {
            match callback.details["what"].as_str() {
                Some("Reconnecting") => instance.reconnecting = true,
                Some("Reconnected") => instance.reconnecting = false,
                // MaaCore stops all tasks if the resolution has changed, and wants a new
                // connection.
                Some("Disconnect" | "ResolutionChanged") => {
                    instance.reconnecting = false;
                    instance.connection = None;
                }
                _ => {}
            }
        }
        if callback.kind == MessageKind::ReportRequest {
            self.backend.report(callback.details);
        } else if let Some(run) = run {
            run.update(|tracker| tracker.handle_callback(callback.kind, callback.details));
        }
    }

    fn worker(&mut self) -> &mut Loaded<B::Core> {
        self.worker
            .as_mut()
            .expect("the worker is loaded before anything else")
    }

    fn core(&mut self) -> &mut B::Core {
        &mut self.worker().core
    }

    fn instance(&mut self) -> Option<&mut Instance> {
        self.worker.as_mut()?.instance.as_mut()
    }
}

/// The last frame that the running tasks have seen, as a PNG file.
pub(crate) fn last_frame(core: &mut impl Core) -> Result<Vec<u8>> {
    core.image()?.ok_or(ExecuteError::NoImage)
}

/// The result of the given asynchronous call, if the callback is about it.
fn call_result(callback: &Callback, id: AsstAsyncCallId) -> Option<bool> {
    let details = &callback.details;
    (callback.kind == MessageKind::AsyncCallInfo
        && details["async_call_id"].as_i64() == Some(id.into()))
    .then(|| details["details"]["ret"].as_bool().unwrap_or(false))
}

fn is_game_offline(callback: &Callback) -> bool {
    callback.kind == MessageKind::SubTaskStart
        && callback.details["details"]["task"] == "OfflineConfirm"
}

fn only_closes_the_game(plan: &RunPlan) -> bool {
    plan.sessions
        .iter()
        .flat_map(|session| session.setup.iter().chain(&session.tasks))
        .all(|task| task.task_type == TaskType::CloseDown)
}

fn describe_position(session: usize, task: Option<usize>, plan: &TaskPlan) -> String {
    let name = plan
        .name
        .as_deref()
        .unwrap_or_else(|| plan.task_type.to_str());
    let session = session + 1;
    match task {
        Some(task) => format!("task {} ({name}) of session {session}", task + 1),
        None => format!("the setup ({name}) of session {session}"),
    }
}

/// The message of an error together with its causes.
pub(crate) fn describe(error: &dyn std::error::Error) -> String {
    let mut message = error.to_string();
    let mut source = error.source();
    while let Some(error) = source {
        message = format!("{message}: {error}");
        source = error.source();
    }
    message
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests;
