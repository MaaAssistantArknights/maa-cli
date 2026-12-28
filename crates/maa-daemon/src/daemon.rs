use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use jiff::Timestamp;
use maa_executor::{Executor, device_dir};
use maa_run_types::{
    AvdController, DeviceKind, DeviceSpec, GenericController, LinuxControl, LinuxInput, MaaFw,
    RunStatus, Submission, WaydroidController, WhenBusy,
};
use tokio::{
    sync::{Notify, mpsc, oneshot},
    task::JoinHandle,
};

use crate::{
    Error, Notifications, Result, RunId, RunInfo,
    queue::{Action, Job, Queue, Ticket},
    runs::Runs,
};

pub(crate) type SharedRuns = Arc<Mutex<Runs>>;

/// Locks a mutex. Nothing that holds one leaves the data in an invalid state if it panics.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A run that a client has submitted.
///
/// The run is cancelled when this is dropped, so that it does not outlive its client, unless it is
/// [detached](Submission::detached).
pub struct SubmittedRun {
    /// The state of the run when it was submitted.
    pub info: Arc<RunInfo>,
    /// What has happened since then.
    pub notifications: Notifications,
    /// The way to cancel the run, or `None` if it is detached.
    runs: Option<SharedRuns>,
}

impl SubmittedRun {
    pub(crate) fn new(
        info: Arc<RunInfo>,
        notifications: Notifications,
        runs: Option<SharedRuns>,
    ) -> Self {
        Self {
            info,
            notifications,
            runs,
        }
    }
}

impl Drop for SubmittedRun {
    fn drop(&mut self) {
        if let Some(runs) = &self.runs {
            // This fails if the run has finished long ago.
            let _ = lock(runs).cancel(self.info.id);
        }
    }
}

/// The queues of all devices, and the runs in them.
///
/// Nothing is opened until the first job. Call [`shutdown`](Self::shutdown) at the end.
///
/// Everything must be called within a Tokio runtime with I/O and time enabled.
pub struct Daemon {
    executor: Arc<Executor>,
    idle_timeout: Duration,
    runs: SharedRuns,
    program: Option<same_file::Handle>,
    pub(crate) restart_requested: Notify,
    /// The queues by the name of the device. They exist until the shutdown.
    queues: Mutex<HashMap<String, QueueHandle>>,
}

struct QueueHandle {
    jobs: mpsc::UnboundedSender<Job>,
    task: JoinHandle<()>,
}

impl Daemon {
    /// Creates a daemon that opens devices with this executor.
    ///
    /// A device is closed after it was not used for the time `idle_timeout`. If this is zero, it is
    /// closed after every run or operation.
    pub fn new(executor: Executor, idle_timeout: Duration) -> Self {
        Self {
            executor: Arc::new(executor),
            idle_timeout,
            runs: SharedRuns::default(),
            program: None,
            restart_requested: Notify::new(),
            queues: Mutex::default(),
        }
    }

    /// Allows clients to request a restart, because a service manager starts the program again
    /// after it has exited with success.
    ///
    /// The launcher of the workers must use the same path of the program as the service.
    ///
    /// # Errors
    ///
    /// Fails if the program cannot be opened, which is necessary to notice an update.
    pub fn managed(mut self) -> std::io::Result<Self> {
        self.program = Some(same_file::Handle::from_path(
            self.executor.launcher.program(),
        )?);
        Ok(self)
    }

    pub(crate) fn restarting(&self) -> bool {
        matches!(lock(&self.runs).check_open(), Err(Error::Restarting))
    }

    pub(crate) fn restart(&self) -> Result<()> {
        let Some(original) = &self.program else {
            return Err(Error::RestartRefused(
                "the daemon was started without --managed",
            ));
        };
        let current = same_file::Handle::from_path(self.executor.launcher.program())
            .map_err(|_| Error::RestartRefused("the daemon program is no longer available"))?;
        if &current == original {
            return Err(Error::RestartRefused(
                "the daemon program has not been replaced",
            ));
        }
        lock(&self.runs).restart()?;
        self.restart_requested.notify_one();
        Ok(())
    }

    /// Adds a run to the queue of its device, and subscribes to it.
    ///
    /// `client` is the name and version of the program that submits it.
    ///
    /// The order of the calls decides the order of the runs, no matter when the returned futures
    /// are polled. With [`WhenBusy::Queue`], the future is ready immediately. With
    /// [`WhenBusy::Fail`], it is ready as soon as the device is open, which takes longer if it was
    /// open with other settings before.
    ///
    /// # Errors
    ///
    /// There is no run if this returns an error:
    ///
    /// - [`Error::InvalidSpec`]: The device is invalid or not supported by this operating system,
    ///   or a path is not absolute.
    /// - [`Error::VersionRemoved`]: MaaCore or its resources have been removed.
    /// - [`Error::Busy`]: The device is in use. Only for [`WhenBusy::Fail`].
    /// - [`Error::Device`]: The device cannot be opened for another reason. With
    ///   [`WhenBusy::Queue`], the run fails instead.
    /// - [`Error::Restarting`]: The daemon has accepted a restart request.
    /// - [`Error::ShuttingDown`]: The daemon accepts no more runs.
    ///
    /// # Cancel safety
    ///
    /// If the future is dropped, there is either no run or it is cancelled. A
    /// [detached](Submission::detached) run may go on.
    pub fn submit(
        &self,
        client: &str,
        submission: Submission,
    ) -> impl Future<Output = Result<SubmittedRun>> + Send + use<> {
        let Submission {
            name,
            device,
            plan,
            when_busy,
            detached,
        } = submission;
        let owner = (!detached).then(|| self.runs.clone());
        answer(self.enqueue(device, |device, reply| {
            let info = RunInfo {
                id: 0,
                name,
                device: device.to_owned(),
                finished: false,
                client: client.to_owned(),
                submitted_at: Timestamp::now(),
                waiting: None,
                status: RunStatus::new(&plan),
            };
            let ticket = match when_busy {
                WhenBusy::Queue => {
                    let (run, info, notifications) = lock(&self.runs).add(info)?;
                    let submitted = SubmittedRun::new(info, notifications, owner);
                    let _ = reply.send(Ok(submitted));
                    Ticket::Queued(run)
                }
                WhenBusy::Fail => {
                    lock(&self.runs).reserve(device)?;
                    Ticket::Immediate { info, owner, reply }
                }
            };
            Ok(Action::Run { plan, ticket })
        }))
    }

    /// Takes a new screenshot as PNG, without starting the environment or the game.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`submit`](Self::submit) with [`WhenBusy::Fail`], or
    /// [`Error::Device`] if the operation fails.
    ///
    /// # Cancel safety
    ///
    /// Dropping the future discards the result but does not cancel the operation.
    pub fn screenshot(
        &self,
        device: DeviceSpec,
    ) -> impl Future<Output = Result<Vec<u8>>> + Send + use<> {
        answer(self.enqueue(device, |device, reply| {
            lock(&self.runs).begin_operation(device)?;
            Ok(Action::Screenshot(reply))
        }))
    }

    /// Clicks a pixel of the screenshot. Reconnecting may repeat the click.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`screenshot`](Self::screenshot).
    ///
    /// # Cancel safety
    ///
    /// Dropping the future does not cancel the click.
    pub fn click(
        &self,
        device: DeviceSpec,
        x: i32,
        y: i32,
    ) -> impl Future<Output = Result<()>> + Send + use<> {
        answer(self.enqueue(device, |device, reply| {
            lock(&self.runs).begin_operation(device)?;
            Ok(Action::Click { x, y, reply })
        }))
    }

    fn enqueue<T>(
        &self,
        spec: DeviceSpec,
        prepare: impl FnOnce(&str, oneshot::Sender<Result<T>>) -> Result<Action>,
    ) -> Result<oneshot::Receiver<Result<T>>> {
        check(&spec)?;
        let locks = maa_worker::lock_shared(&spec.core)?;
        let dir = device_dir(&self.executor.state_dir, &spec.device);
        let device = dir.file_name().unwrap_or_default().to_string_lossy();
        // The runs are executed in the order of their IDs, so this stays locked until the end.
        let mut queues = lock(&self.queues);
        let (reply, answer) = oneshot::channel();
        let action = prepare(&device, reply)?;
        let queue = queues.entry(device.into_owned());
        let queue = queue.or_insert_with(|| self.start_queue());
        // The queue only ends after the shutdown, when no job can be added.
        let _ = queue.jobs.send(Job {
            spec,
            locks,
            action,
        });
        Ok(answer)
    }

    fn start_queue(&self) -> QueueHandle {
        let (jobs, receiver) = mpsc::unbounded_channel();
        let queue = Queue {
            executor: self.executor.clone(),
            runs: self.runs.clone(),
            idle_timeout: self.idle_timeout,
            kept: None,
        };
        QueueHandle {
            jobs,
            task: tokio::spawn(queue.serve(receiver)),
        }
    }

    /// Returns all runs that have not finished and the last ones that have, in the order of their
    /// IDs.
    pub fn list(&self) -> Vec<Arc<RunInfo>> {
        lock(&self.runs).list()
    }

    /// Returns the current state of a run, and the notifications about it from now on.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] if the run does not exist, or has finished long ago.
    pub fn subscribe(&self, id: RunId) -> Result<(Arc<RunInfo>, Notifications)> {
        lock(&self.runs).subscribe(id)
    }

    /// Requests a run to stop, and returns immediately.
    ///
    /// A run that has not started ends right away. The game and the environment are left as they
    /// are. Nothing happens if the run has already finished.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] if the run does not exist, or has finished long ago.
    pub fn cancel(&self, id: RunId) -> Result<()> {
        lock(&self.runs).cancel(id)
    }

    /// Cancels all runs, waits for their end and closes all devices.
    ///
    /// Nothing can be submitted any more, but the results are still available.
    ///
    /// # Cancel safety
    ///
    /// If the future is dropped, the shutdown continues, but nobody can wait for it any more.
    pub async fn shutdown(&self) {
        let queues = {
            let mut queues = lock(&self.queues);
            lock(&self.runs).close();
            std::mem::take(&mut *queues)
        };
        // Without a sender, the queues end after the last job.
        let tasks: Vec<_> = queues.into_values().map(|queue| queue.task).collect();
        for task in tasks {
            if let Err(error) = task.await {
                log::error!("A queue has ended unexpectedly: {error}");
            }
        }
    }
}

async fn answer<T>(queued: Result<oneshot::Receiver<Result<T>>>) -> Result<T> {
    queued?.await.unwrap_or(Err(Error::ShuttingDown))
}

fn check(spec: &DeviceSpec) -> Result<()> {
    let invalid = |error: maa_executor::Error| Error::InvalidSpec(error.to_string());
    maa_executor::check_device(spec).map_err(invalid)?;

    let core = &spec.core;
    // The system searches for the library if it is only a name.
    if core.library.parent() != Some(Path::new("")) {
        absolute(&core.library)?;
    }
    for path in core.resources.iter().chain(&core.locks) {
        absolute(path)?;
    }
    match &spec.device {
        DeviceKind::Generic {
            controller: GenericController::Adb(adb),
        } => absolute(&adb.adb.adb_path)?,
        DeviceKind::Generic {
            controller: GenericController::MaaFw(unit),
        } => match unit {
            MaaFw::Linux { control, .. } => linux_paths(control)?,
            MaaFw::AndroidNative(native) => absolute(&native.library_path)?,
        },
        DeviceKind::Avd {
            adb,
            launch,
            controller,
        } => {
            absolute(&adb.adb_path)?;
            if let Some(launch) = launch {
                absolute(&launch.emulator)?;
            }
            if let AvdController::ModAvd { root: Some(root) } = controller {
                absolute(root)?;
            }
        }
        DeviceKind::MuMu { instance, .. } | DeviceKind::LdPlayer { instance, .. } => {
            absolute(&instance.adb_path)?;
            absolute(&instance.manager)?;
            absolute(&instance.path)?;
        }
        DeviceKind::Waydroid {
            adb_path,
            controller,
        } => {
            absolute(adb_path)?;
            if let WaydroidController::MaaFw {
                control,
                runtime_dir,
            } = controller
            {
                if let Some(dir) = runtime_dir {
                    absolute(dir)?;
                }
                linux_paths(control)?;
            }
        }
        DeviceKind::PlayCover(_) => {}
    }
    Ok(())
}

fn linux_paths(control: &LinuxControl) -> Result<()> {
    if let Some(path) = &control.wayland_display {
        absolute(path)?;
    }
    match &control.input {
        LinuxInput::Wlr {} => Ok(()),
        LinuxInput::UInput { device_path, .. } => absolute(device_path),
        LinuxInput::Libei { socket_path } => absolute(socket_path),
    }
}

fn absolute(path: impl AsRef<Path>) -> Result<()> {
    let path = path.as_ref();
    if !path.is_absolute() {
        return Err(Error::InvalidSpec(format!(
            "the path {} is not absolute",
            path.display()
        )));
    }
    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::fs;

    use maa_executor::Error as DeviceError;
    use maa_run_types::{Adb, AdbTouchMode, AvdLaunch, Outcome, PlayTools, TaskState};
    use tokio::time::sleep;

    use super::*;
    use crate::{
        Waiting,
        testing::{IDLE_TIMEOUT, Program, finish, outcome, wait_for, wait_for_task, wait_until},
    };

    fn adb(spec: &mut DeviceSpec) -> &mut Adb {
        let DeviceKind::Generic {
            controller: GenericController::Adb(adb),
        } = &mut spec.device
        else {
            panic!("expected an ADB device")
        };
        adb
    }

    #[tokio::test]
    async fn one_run_after_the_other_on_each_device() {
        let program = Program::new();
        assert!(program.daemon.list().is_empty());
        let mut first = program.run("a", "long").await;
        assert_eq!((first.info.id, first.info.waiting), (1, None));
        assert_eq!(
            (&*first.info.device, &*first.info.client, &*first.info.name),
            ("a", "test/1.0", "test")
        );
        let mut second = program.run("a", "x").await;
        assert_eq!(
            (second.info.id, second.info.waiting),
            (2, Some(Waiting::Runs))
        );

        // Another device does not have to wait.
        let mut other = program.run("b", "x").await;
        assert_eq!((other.info.id, other.info.waiting), (3, None));
        assert_eq!(outcome(&finish(&mut other).await), Outcome::Succeeded);

        wait_for_task(&mut first).await;
        let list = program.daemon.list();
        let finished: Vec<_> = list.iter().map(|run| (run.id, run.finished)).collect();
        assert_eq!(finished, [(1, false), (2, false), (3, true)]);
        assert_eq!(list[1].waiting, Some(Waiting::Runs));

        program.daemon.cancel(1).unwrap();
        assert_eq!(outcome(&finish(&mut first).await), Outcome::Cancelled);
        let second = finish(&mut second).await;
        assert_eq!(outcome(&second), Outcome::Succeeded);
        assert_eq!(program.daemon.list()[1], second);
        program.daemon.shutdown().await;
    }

    #[tokio::test]
    async fn restart_requires_an_idle_daemon() {
        let mut program = Program::new();
        // The program at the worker path has a different identity from the original.
        let original = tempfile::tempfile().unwrap();
        program.daemon.program = Some(same_file::Handle::from_file(original).unwrap());
        let daemon = &program.daemon;
        let click = daemon.click(program.spec("a"), 640, 360);
        drop(daemon.screenshot(program.spec("b")));
        assert!(matches!(
            daemon.restart(),
            Err(Error::RestartRefused("a device operation is in progress"))
        ));
        click.await.unwrap();
        daemon.screenshot(program.spec("b")).await.unwrap();

        let mut submission = program.submission("a", "long");
        submission.when_busy = WhenBusy::Fail;
        let run = daemon.submit("client", submission);
        // The device is reserved, but the run has no ID yet.
        assert!(daemon.list().is_empty());
        assert!(matches!(
            daemon.restart(),
            Err(Error::RestartRefused("a run has not finished"))
        ));
        let mut run = run.await.unwrap();
        assert!(matches!(
            daemon.restart(),
            Err(Error::RestartRefused("a run has not finished"))
        ));
        daemon.cancel(run.info.id).unwrap();
        finish(&mut run).await;

        daemon.restart().unwrap();
        assert!(matches!(daemon.restart(), Err(Error::Restarting)));
        assert!(matches!(
            program.submit(program.submission("a", "x")).await,
            Err(Error::Restarting)
        ));
        assert!(matches!(
            daemon.click(program.spec("b"), 1, 2).await,
            Err(Error::Restarting)
        ));
        daemon.shutdown().await;
    }

    #[tokio::test]
    async fn operations_in_order() {
        let program = Program::new();
        let daemon = &program.daemon;
        let spec = || program.spec("a");
        let first = daemon.screenshot(spec());
        let second = daemon.click(spec(), 640, 360);
        let third = daemon.screenshot(spec());
        let mut immediate = program.submission("a", "long");
        immediate.when_busy = WhenBusy::Fail;
        let run = daemon.submit("test/1.0", immediate);
        assert!(matches!(daemon.screenshot(spec()).await, Err(Error::Busy)));
        third.await.unwrap();
        second.await.unwrap();
        first.await.unwrap();
        let calls = fs::read_to_string(program.calls_path("a")).unwrap();
        assert!(
            calls.starts_with("load\nconnect a\nscreencap\nclick 640 360\nscreencap\n"),
            "{calls}"
        );
        let mut run = run.await.unwrap();
        wait_for_task(&mut run).await;
        assert!(matches!(
            daemon.click(spec(), 640, 360).await,
            Err(Error::Busy)
        ));
        daemon.cancel(run.info.id).unwrap();
        finish(&mut run).await;
        daemon.screenshot(spec()).await.unwrap();
        daemon.shutdown().await;
        assert!(matches!(
            daemon.screenshot(spec()).await,
            Err(Error::ShuttingDown)
        ));
    }

    #[tokio::test]
    async fn device_after_operations() {
        let program = Program::new();
        let daemon = &program.daemon;
        let mut spec = program.spec("a");
        let other = program.other_program();
        let device = other.open(spec.clone()).unwrap();
        assert!(matches!(
            daemon.screenshot(spec.clone()).await,
            Err(Error::Busy)
        ));
        device.close().await;
        daemon.screenshot(spec.clone()).await.unwrap();
        let run = async || finish(&mut program.run("a", "x").await).await;
        run().await;
        assert_eq!(program.count_calls("a", "load"), 1);
        fs::write(program.dir.path().join("core/resource/tasks.json"), "{}").unwrap();
        daemon.click(spec.clone(), 640, 360).await.unwrap();
        assert_eq!(program.count_calls("a", "load"), 1);
        run().await;
        assert_eq!(program.count_calls("a", "load"), 2);
        adb(&mut spec).adb.adb_lite = true;
        daemon.screenshot(spec.clone()).await.unwrap();
        assert_eq!(program.count_calls("a", "load"), 3);
        // An invalid position leaves the connection intact.
        assert!(daemon.click(spec.clone(), 1280, 0).await.is_err());
        assert!(matches!(other.open(spec.clone()), Err(DeviceError::InUse)));
        assert!(daemon.click(spec.clone(), 0, 0).await.is_err());
        drop(other.open(spec.clone()).unwrap());
        daemon.shutdown().await;

        let local = Daemon::new(program.other_program(), Duration::ZERO);
        local.screenshot(spec.clone()).await.unwrap();
        drop(other.open(spec).unwrap());
        local.shutdown().await;
    }

    #[tokio::test]
    async fn device_is_kept_for_a_while() {
        let program = Program::new();
        for _ in 0..2 {
            let mut submission = program.submission("a", "x");
            submission.when_busy = WhenBusy::Fail;
            let mut run = program.submit(submission).await.unwrap();
            assert_eq!(outcome(&finish(&mut run).await), Outcome::Succeeded);
        }
        assert_eq!(program.count_calls("a", "load"), 1);
        assert_eq!(program.count_calls("a", "connect"), 1);

        // Nobody else can use it until it was idle for some time.
        let other = program.other_program();
        let open = || other.open(program.spec("a"));
        assert!(matches!(open(), Err(DeviceError::InUse)));
        sleep(IDLE_TIMEOUT).await;
        wait_until(|| open().is_ok()).await;

        let mut run = program.run("a", "x").await;
        finish(&mut run).await;
        assert_eq!(program.count_calls("a", "load"), 2);
        program.daemon.shutdown().await;
        drop(open().unwrap());
    }

    #[tokio::test]
    async fn device_that_is_not_kept() {
        let program = Program::new();
        let is_closed = async |daemon: &Daemon, submission| {
            let mut run = daemon.submit("test/1.0", submission).await.unwrap();
            finish(&mut run).await;
            let device = program.other_program().open(program.spec("a"));
            // The device is available as soon as the run has finished.
            !matches!(device.map(drop), Err(DeviceError::InUse))
        };
        assert!(!is_closed(&program.daemon, program.submission("a", "x")).await);

        let mut close_game = program.submission("a", "x");
        close_game.plan.close_game = true;
        assert!(is_closed(&program.daemon, close_game).await);
        // The next run would load MaaCore again.
        assert!(is_closed(&program.daemon, program.submission("a", "fail")).await);
        // MaaCore was not loaded at all.
        let mut nothing = program.submission("a", "x");
        nothing.plan.sessions.clear();
        assert!(is_closed(&program.daemon, nothing).await);
        program.daemon.shutdown().await;

        let daemon = Daemon::new(program.other_program(), Duration::ZERO);
        assert!(is_closed(&daemon, program.submission("a", "x")).await);
        daemon.shutdown().await;
    }

    #[tokio::test]
    async fn changes_need_another_worker() {
        let program = Program::new();
        let run = async |adb_lite, touch_mode| {
            let mut submission = program.submission("a", "x");
            let controller = adb(&mut submission.device);
            controller.adb.adb_lite = adb_lite;
            controller.touch_mode = touch_mode;
            let mut run = program.submit(submission).await.unwrap();
            assert_eq!(outcome(&finish(&mut run).await), Outcome::Succeeded);
            program.count_calls("a", "load")
        };
        assert_eq!(run(false, AdbTouchMode::MaaTouch).await, 1);
        assert_eq!(run(true, AdbTouchMode::MaaTouch).await, 2);
        assert_eq!(run(true, AdbTouchMode::MiniTouch).await, 3);
        assert_eq!(run(true, AdbTouchMode::MiniTouch).await, 3);
        fs::write(program.dir.path().join("core/resource/tasks.json"), "{}").unwrap();
        assert_eq!(run(true, AdbTouchMode::MiniTouch).await, 4);
        program.daemon.shutdown().await;
    }

    #[tokio::test]
    async fn run_that_must_not_wait() {
        let program = Program::new();
        let submission = || {
            let mut submission = program.submission("a", "long");
            submission.when_busy = WhenBusy::Fail;
            submission
        };
        // While another program uses the device.
        let device = program.other_program().open(program.spec("a")).unwrap();
        let refused = async || program.submit(submission()).await.map(drop).unwrap_err();
        assert!(matches!(refused().await, Error::Busy));
        assert!(program.daemon.list().is_empty());
        device.close().await;

        // While another run uses it, even if it has only just been submitted.
        let (first, second) =
            tokio::join!(program.submit(submission()), program.submit(submission()));
        assert!(matches!(second, Err(Error::Busy)));
        let mut run = first.unwrap();
        assert_eq!(run.info.id, 1);
        assert!(matches!(refused().await, Error::Busy));
        program.daemon.cancel(run.info.id).unwrap();
        finish(&mut run).await;

        // The client goes away while the previous device is being closed.
        let mut submission = submission();
        adb(&mut submission.device).adb.adb_lite = true;
        tokio::select! {
            biased;
            _ = program.submit(submission) => {}
            () = tokio::task::yield_now() => {}
        }
        wait_until(|| program.daemon.list().iter().all(|run| run.finished)).await;
        let mut run = program.run("a", "x").await;
        assert_eq!(outcome(&finish(&mut run).await), Outcome::Succeeded);
        program.daemon.shutdown().await;
    }

    #[tokio::test]
    async fn waiting_for_another_program() {
        let program = Program::new();
        let device = program.other_program().open(program.spec("a")).unwrap();
        let mut first = program.run("a", "x").await;
        let mut second = program.run("a", "x").await;
        wait_for(&mut first, |info| info.waiting == Some(Waiting::Program)).await;

        // The next one takes its place.
        program.daemon.cancel(first.info.id).unwrap();
        assert_eq!(outcome(&finish(&mut first).await), Outcome::Cancelled);
        wait_for(&mut second, |info| info.waiting == Some(Waiting::Program)).await;
        device.close().await;
        wait_for(&mut second, |info| info.waiting.is_none()).await;
        assert_eq!(outcome(&finish(&mut second).await), Outcome::Succeeded);
        program.daemon.shutdown().await;
    }

    #[tokio::test]
    async fn cancelled_in_the_queue() {
        let program = Program::new();
        let mut first = program.run("a", "long").await;
        let mut second = program.run("a", "x").await;
        program.daemon.cancel(second.info.id).unwrap();
        let second = finish(&mut second).await;
        assert_eq!(outcome(&second), Outcome::Cancelled);
        assert_eq!(second.status.sessions[0].tasks[0].state, TaskState::Skipped);
        // Neither the other run nor the finished one is affected.
        program.daemon.cancel(second.id).unwrap();
        assert!(!program.daemon.list()[0].finished);
        assert!(matches!(program.daemon.cancel(3), Err(Error::NotFound(3))));

        program.daemon.cancel(first.info.id).unwrap();
        finish(&mut first).await;
        assert_eq!(program.count_calls("a", "append x"), 0);
        program.daemon.shutdown().await;
    }

    #[tokio::test]
    async fn runs_end_with_their_client() {
        let program = Program::new();
        let mut running = program.run("a", "long").await;
        let waiting = program.run("a", "x").await;
        wait_for_task(&mut running).await;
        let outcomes = || {
            let runs = program.daemon.list();
            let finished = runs.iter().filter(|run| run.finished);
            finished.map(outcome).collect::<Vec<_>>()
        };
        drop(waiting);
        assert_eq!(outcomes(), [Outcome::Cancelled]);
        drop(running);
        wait_until(|| outcomes() == [Outcome::Cancelled; 2]).await;

        // Even if the client does not wait for the answer.
        let submission = program.submission("a", "x");
        drop(program.daemon.submit("test/1.0", submission));
        assert_eq!(outcomes(), [Outcome::Cancelled; 3]);
        program.daemon.shutdown().await;
    }

    #[tokio::test]
    async fn invalid_submissions() {
        let program = Program::new();
        let with = async |change: &dyn Fn(&mut DeviceSpec)| {
            let mut submission = program.submission("a", "x");
            change(&mut submission.device);
            program.submit(submission).await.map(drop).unwrap_err()
        };
        let invalid: [&dyn Fn(&mut DeviceSpec); 6] = [
            &|spec| adb(spec).adb.address.clear(),
            &|spec| {
                spec.device = DeviceKind::PlayCover(PlayTools {
                    address: String::new(),
                    screencap_mode: Default::default(),
                })
            },
            &|spec| {
                let mut endpoint = adb(spec).adb.clone();
                endpoint.address = "emulator-5554".to_owned();
                spec.device = DeviceKind::Avd {
                    adb: endpoint,
                    controller: AvdController::Adb {
                        touch_mode: Default::default(),
                    },
                    launch: Some(AvdLaunch {
                        name: "demo".to_owned(),
                        emulator: "emulator".to_owned(),
                        args: vec![],
                    }),
                };
            },
            &|spec| adb(spec).adb.adb_path = "adb".to_owned(),
            &|spec| spec.core.library = "core/library".into(),
            &|spec| spec.core.resources.push("resources".into()),
        ];
        for change in invalid {
            let error = with(change).await;
            assert!(matches!(error, Error::InvalidSpec(_)), "{error}");
        }
        let missing = program.dir.path().join("usage.lock");
        let error = with(&|spec| spec.core.locks = vec![missing.clone()]).await;
        assert!(matches!(error, Error::VersionRemoved));
        assert!(program.daemon.list().is_empty());

        // PlayCover has no ADB path to validate.
        let mut spec = program.spec("a");
        spec.device = DeviceKind::PlayCover(PlayTools {
            address: "127.0.0.1:1".into(),
            screencap_mode: Default::default(),
        });
        check(&spec).unwrap();
        program.daemon.shutdown().await;
    }

    #[tokio::test]
    async fn device_that_cannot_be_opened() {
        let program = Program::new();
        // The directory of the device cannot be created.
        fs::write(program.dir.path().join("devices"), "").unwrap();
        let mut run = program.run("a", "x").await;
        let run = finish(&mut run).await;
        assert_eq!(outcome(&run), Outcome::Failed);
        assert!(run.status.errors[0].contains("failed to lock the device"));
        assert_eq!(run.status.sessions[0].tasks[0].state, TaskState::Skipped);

        let mut submission = program.submission("a", "x");
        submission.when_busy = WhenBusy::Fail;
        let error = program.submit(submission).await.map(drop).unwrap_err();
        assert!(matches!(error, Error::Device(DeviceError::Lock(_))));
        assert_eq!(program.daemon.list().len(), 1);
        program.daemon.shutdown().await;
    }

    #[tokio::test]
    async fn files_stay_locked_while_they_are_needed() {
        let program = Program::new();
        let path = program.dir.path().join("usage.lock");
        fs::write(&path, "").unwrap();
        let is_locked = || {
            let file = fs::File::open(&path).unwrap();
            file.try_lock().is_err()
        };
        let submit = async |task| {
            let mut submission = program.submission("a", task);
            submission.device.core.locks = vec![path.clone()];
            program.submit(submission).await.unwrap()
        };
        let device = program.other_program().open(program.spec("a")).unwrap();
        let mut run = submit("x").await;
        assert!(is_locked());
        device.close().await;
        finish(&mut run).await;
        assert!(is_locked());
        wait_until(|| !is_locked()).await;

        let mut spec = program.spec("a");
        spec.core.locks = vec![path.clone()];
        let screenshot = program.daemon.screenshot(spec);
        assert!(is_locked());
        screenshot.await.unwrap();
        assert!(is_locked());
        wait_until(|| !is_locked()).await;
        program.daemon.shutdown().await;
    }

    #[tokio::test]
    async fn shutdown_ends_everything() {
        let program = Program::new();
        let mut kept = program.run("b", "x").await;
        finish(&mut kept).await;
        let mut running = program.run("a", "long").await;
        let mut waiting = program.run("a", "x").await;
        wait_for_task(&mut running).await;
        program.daemon.shutdown().await;
        for run in [&mut running, &mut waiting] {
            assert_eq!(outcome(&finish(run).await), Outcome::Cancelled);
        }
        for address in ["a", "b"] {
            drop(program.other_program().open(program.spec(address)).unwrap());
        }
        for when_busy in [WhenBusy::Queue, WhenBusy::Fail] {
            let mut submission = program.submission("a", "x");
            submission.when_busy = when_busy;
            let error = program.submit(submission).await.map(drop).unwrap_err();
            assert!(matches!(error, Error::ShuttingDown));
        }
        assert_eq!(program.daemon.list().len(), 3);
    }
}
