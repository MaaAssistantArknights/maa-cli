use std::{
    fs::{self, File, TryLockError},
    path::{Path, PathBuf},
    pin::{Pin, pin},
    time::Duration,
};

use log::warn;
use maa_run_types::Controller;
use maa_worker::{Error as WorkerError, Event, Events, Launcher, Task, Worker};
use tokio::time::timeout;

use crate::{
    DeviceSpec,
    connection::connect_to,
    env::{EnvError, Environment, MayStart, Target},
    error::{Error, Result, describe},
    report::Reporter,
};

/// The time that MaaCore may take to explain in a message why it did not accept a task.
const EXPLANATION: Duration = Duration::from_millis(500);
/// The time to wait for the last reports.
const REPORTS: Duration = Duration::from_secs(10);

/// The means to control a device. A run takes them from the [`Device`](crate::Device) and returns
/// them at the end.
pub(crate) struct Control {
    pub spec: DeviceSpec,
    pub env: Environment,
    pub launcher: Launcher,
    pub user_dir: PathBuf,
    pub reporter: Reporter,
    /// The current worker.
    ///
    /// It stays here even if an operation is abandoned, so that whoever loads MaaCore again or
    /// unlocks the device first waits for the end of the process.
    pub loaded: Option<Loaded>,
    /// The lock of the device. It is the last field, so that the worker is dropped before the
    /// device is unlocked.
    pub _lock: DeviceLock,
}

pub(crate) struct Loaded {
    pub worker: Worker,
    pub events: Events,
    pub state: State,
}

/// The state of a worker.
///
/// A worker connects only once. After any failure it is replaced, which is quick and always works,
/// while MaaCore does not notice every broken connection and cannot recover from all errors.
#[derive(PartialEq)]
pub(crate) enum State {
    /// The worker has not been connected yet.
    New,
    /// The worker is connected to this instance of the device.
    Connected(Target),
    /// The worker is only kept to be shut down properly.
    Broken,
}

pub(crate) type OnMessage<'a> = &'a mut (dyn FnMut(maa_run_types::callback::Event) + Send);
type Call<'a, T> = Pin<Box<dyn Future<Output = maa_worker::Result<T>> + Send + 'a>>;

/// The lock of a device, which proves that nobody else controls it.
///
/// [`Executor::open`](crate::Executor::open) takes it for its [`Device`](crate::Device). Anything
/// else that controls a device or changes its directory has to take it as well. Dropping it unlocks
/// the device.
pub struct DeviceLock(File);

impl DeviceLock {
    /// Locks the device with this [directory](crate::device_dir), which is created if necessary.
    ///
    /// # Errors
    ///
    /// - [`Error::InUse`]: Another program has locked the device.
    /// - [`Error::Lock`]: The directory could not be created or locked.
    pub fn new(device_dir: &Path) -> Result<Self> {
        fs::create_dir_all(device_dir).map_err(Error::Lock)?;
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(device_dir.join("device.lock"))
            .map_err(Error::Lock)?;
        file.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => Error::InUse,
            TryLockError::Error(error) => Error::Lock(error),
        })?;
        Ok(Self(file))
    }
}

impl Drop for DeviceLock {
    fn drop(&mut self) {
        // Closing the file is not enough: a process that is just being started by another thread
        // still has a copy of it.
        let _ = self.0.unlock();
    }
}

impl Control {
    /// Lets MaaCore check the parameters of tasks.
    pub async fn check(&mut self, tasks: &[Task], on_message: OnMessage<'_>) -> Result<()> {
        let (loaded, _) = self.load().await?;
        let check = loaded.worker.check(tasks);
        let result = listen(&mut loaded.events, on_message, check).await;
        if matches!(result, Err(WorkerError::Rejected(_))) {
            let nothing = std::future::pending::<()>();
            let explanation = listen(&mut loaded.events, on_message, nothing);
            let _ = timeout(EXPLANATION, explanation).await;
        }
        Ok(result?)
    }

    /// Makes sure that MaaCore can connect to the current instance.
    ///
    /// `started_env` is set if this starts the environment, even if something else fails.
    pub async fn ensure_running(
        &mut self,
        may_start: MayStart,
        started_env: &mut bool,
    ) -> Result<Target> {
        let mut started = false;
        let target = self.env.ensure_running(may_start, &mut started).await;
        *started_env |= started && self.env.exists();
        if started {
            self.disconnect();
        }
        self.update_target(target)
    }

    async fn current_target(&mut self) -> Result<Target> {
        let target = self.env.target().await;
        self.update_target(target)
    }

    fn update_target(&mut self, target: Result<Target, EnvError>) -> Result<Target> {
        let target = target.inspect_err(|_| self.disconnect())?;
        if let Some(loaded) = &mut self.loaded
            && let State::Connected(previous) = &loaded.state
            && previous != &target
        {
            loaded.state = State::Broken;
        }
        Ok(target)
    }

    /// Closes the game directly if possible. Returns whether to run MaaCore's CloseDown.
    pub async fn prepare_close(&mut self, on_message: OnMessage<'_>) -> Result<bool> {
        let target = match &self.env {
            Environment::Waydroid(_) | Environment::Windows(_) => {
                match self.current_target().await {
                    Err(Error::Env(EnvError::NotRunning(_))) => return Ok(false),
                    result => result?,
                }
            }
            _ => {
                let running = self.env.is_running().await;
                if !matches!(running, Ok(true)) {
                    self.disconnect();
                    return Ok(running?);
                }
                Target::Fixed
            }
        };
        if let (Environment::Waydroid(device), Target::Waydroid { address }) = (&self.env, &target)
        {
            device.close_game(address, self.spec.client_type).await?;
            return Ok(false);
        }
        self.connect(target, on_message).await?;
        Ok(true)
    }

    pub async fn stop_env(&mut self) -> Result<()> {
        self.disconnect();
        Ok(self.env.stop().await?)
    }

    /// Makes sure that the connection works.
    ///
    /// `started_env` is set if this starts the environment, even if something else fails.
    pub async fn prepare(
        &mut self,
        may_start: MayStart,
        started_env: &mut bool,
        on_message: OnMessage<'_>,
    ) -> Result<&mut Loaded> {
        let target = if may_start.env || may_start.game {
            self.ensure_running(may_start, started_env).await?
        } else {
            self.current_target().await?
        };
        if may_start.game
            && let Environment::Waydroid(device) = &self.env
        {
            device.start_game(self.spec.client_type).await?;
        }

        if let Some(loaded) = self.connected() {
            let screenshot = loaded.worker.screenshot();
            // The device may be gone by now.
            if listen(&mut loaded.events, on_message, screenshot)
                .await
                .is_err()
            {
                loaded.state = State::Broken;
            }
        }
        self.connect(target, on_message).await
    }

    async fn connect(&mut self, target: Target, on_message: OnMessage<'_>) -> Result<&mut Loaded> {
        let connection = connect_to(&self.spec, &target)?;
        let (loaded, env) = self.load().await?;
        if loaded.state == State::New {
            if let (Environment::Waydroid(device), Controller::Adb(controller)) =
                (env, &connection.controller)
            {
                device.prepare_adb(&controller.adb.address).await?;
            }
            loaded.state = State::Broken;
            let connect = loaded.worker.connect(&connection);
            listen(&mut loaded.events, on_message, connect).await?;
            loaded.state = State::Connected(target);
        }
        Ok(loaded)
    }

    /// Returns the worker if it is connected as far as anyone knows.
    pub fn connected(&mut self) -> Option<&mut Loaded> {
        self.loaded.as_mut().filter(|loaded| loaded.is_connected())
    }

    /// Takes out the worker if it is connected as far as anyone knows.
    pub fn take_connected(&mut self) -> Option<Loaded> {
        self.loaded.take_if(|loaded| loaded.is_connected())
    }

    /// Carries out an operation while no task is running.
    ///
    /// If the previous connection does not work any more, this connects again and repeats the
    /// operation.
    pub async fn call<T>(&mut self, call: impl Fn(&mut Worker) -> Call<'_, T>) -> Result<T> {
        let target = self.current_target().await?;
        if let Some(loaded) = self.connected()
            && let Ok(result) = loaded.call(&call).await
        {
            return Ok(result);
        }
        self.connect(target, &mut |_| {}).await?.call(call).await
    }

    /// Marks the worker as broken, so that the next operation connects again.
    pub fn disconnect(&mut self) {
        if let Some(loaded) = &mut self.loaded {
            loaded.state = State::Broken;
        }
    }

    /// Shuts the worker down, sends the last reports and unlocks the device.
    pub async fn close(mut self) {
        let shutdown = async {
            if let Some(loaded) = &mut self.loaded {
                loaded.shutdown().await;
            }
        };
        tokio::join!(shutdown, self.reporter.finish(REPORTS));
    }

    async fn unload(&mut self) {
        if let Some(loaded) = &mut self.loaded {
            loaded.shutdown().await;
            self.loaded = None;
        }
    }

    /// Loads or reuses the worker and borrows the environment for connection preparation.
    async fn load(&mut self) -> Result<(&mut Loaded, &Environment)> {
        if let Some(loaded) = &mut self.loaded
            && (loaded.state == State::Broken || loaded.worker.is_lost())
        {
            // The next one uses the same log file.
            self.unload().await;
        }
        let loaded = match &mut self.loaded {
            Some(loaded) => loaded,
            loaded => {
                let (worker, events) = self
                    .launcher
                    .launch(&self.spec.core, &self.user_dir, self.reporter.handler())
                    .await?;
                loaded.insert(Loaded {
                    worker,
                    events,
                    state: State::New,
                })
            }
        };
        Ok((loaded, &self.env))
    }
}

impl Loaded {
    async fn call<T>(&mut self, call: impl FnOnce(&mut Worker) -> Call<'_, T>) -> Result<T> {
        let result = listen(&mut self.events, &mut |_| {}, call(&mut self.worker)).await;
        if result.is_err() {
            self.state = State::Broken;
        }
        Ok(result?)
    }

    fn is_connected(&self) -> bool {
        matches!(self.state, State::Connected(_)) && !self.worker.is_lost()
    }

    async fn shutdown(&mut self) {
        let was_lost = self.worker.is_lost();
        if let Err(lost) = self.worker.shutdown().await
            && !was_lost
        {
            warn!("MaaCore did not end properly: {}", describe(&lost));
        }
    }
}

/// Carries out an operation of the worker, and forwards what MaaCore reports in the meantime.
async fn listen<T>(
    events: &mut Events,
    on_message: OnMessage<'_>,
    operation: impl Future<Output = T>,
) -> T {
    let mut operation = pin!(operation);
    loop {
        tokio::select! {
            // What belongs to the operation arrives before its result.
            biased;
            Some(event) = events.recv() => if let Event::Message(message) = event {
                on_message(message);
            },
            result = &mut operation => return result,
        }
    }
}
