use std::{
    fs::{self, File, TryLockError},
    path::{Path, PathBuf},
    pin::{Pin, pin},
    time::Duration,
};

use log::warn;
use maa_run_types::{GenericController, MaaFw, WaydroidController};
use maa_worker::{Error as WorkerError, Event, Events, Launcher, Rejected, Task, Worker};
use tokio::time::timeout;

use crate::{
    DeviceKind, DeviceSpec,
    connection::connect_to,
    device::dir_name,
    env::{Environment, MayStart, Target, WindowsStatus},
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
    /// A dynamic ADB address can also be accessed through a generic ADB profile.
    pub adb_lock: Option<(String, DeviceLock)>,
    pub _display_lock: Option<DeviceLock>,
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
    /// The Linux control unit captures and sends input, but cannot manage applications.
    pub fn requires_manual_game(&self) -> bool {
        matches!(self.spec.device, DeviceKind::Generic {
            controller: GenericController::MaaFw(MaaFw::Linux { .. }),
        })
    }

    pub fn uses_adb_for_game(&self) -> bool {
        matches!(self.spec.device, DeviceKind::Waydroid {
            controller: WaydroidController::MaaFw { .. },
            ..
        })
    }

    /// Recheck the instance before using ADB, even if there is no connected worker.
    pub async fn close_game(&mut self) -> Result<()> {
        let Environment::Waydroid(waydroid) = &self.env else {
            return Err(Error::InvalidSpec("ADB game control requires Waydroid"));
        };
        let waydroid = waydroid.clone();
        let (address, _) = waydroid
            .ensure_running(false, &mut false, crate::env::START_LIMIT)
            .await?;
        self.lock_adb(&address).await?;
        waydroid
            .game(&address, self.spec.client_type.to_package(), false)
            .await?;
        Ok(())
    }

    /// Lets MaaCore check the parameters of tasks.
    pub async fn check(&mut self, tasks: &[Task], on_message: OnMessage<'_>) -> Result<()> {
        let loaded = self.load().await?;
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
        let target = self
            .env
            .ensure_running(may_start, &mut started)
            .await
            .and_then(|target| self.resolve_display(target));
        *started_env |= started && self.env.exists();
        if started
            || (matches!(self.env, Environment::Windows(_) | Environment::Waydroid(_))
                && target.is_err())
        {
            self.disconnect();
        }
        let target = target?;
        self.update_target(&target).await?;
        Ok(target)
    }

    /// Resolve the display from the same status report as the address.
    fn resolve_display(&self, target: Target) -> std::result::Result<Target, crate::EnvError> {
        let Target::Waydroid { address, display } = target else {
            return Ok(target);
        };
        let display = match (&self.env, &self.spec.device) {
            (
                Environment::Waydroid(session),
                DeviceKind::Waydroid {
                    controller:
                        WaydroidController::MaaFw {
                            control,
                            runtime_dir,
                        },
                    ..
                },
            ) if control.uses_wlr() || control.wayland_display.is_some() => {
                Some(session.display_socket(display.as_deref(), runtime_dir.as_deref())?)
            }
            _ => None,
        };
        Ok(Target::Waydroid { address, display })
    }

    /// Stops using a previous instance before releasing the lock on its ADB address.
    async fn update_target(&mut self, target: &Target) -> Result<()> {
        if let Some(loaded) = &mut self.loaded
            && let State::Connected(previous) = &loaded.state
            && previous != target
        {
            loaded.state = State::Broken;
        }
        let address = match target {
            Target::Windows(instance) if matches!(self.spec.device, DeviceKind::MuMu { .. }) => {
                &instance.address
            }
            Target::Waydroid { address, .. } => address,
            _ => return Ok(()),
        };
        self.lock_adb(address).await
    }

    async fn lock_adb(&mut self, address: &str) -> Result<()> {
        let name = dir_name(address);
        if let Some((previous, _)) = &self.adb_lock {
            if *previous == name {
                return Ok(());
            }
            self.unload().await;
            self.adb_lock = None;
        }
        let lock = DeviceLock::new(&self.user_dir.with_file_name(&name))?;
        self.adb_lock = Some((name, lock));
        Ok(())
    }

    /// Returns whether the environment is running and checks the current Windows instance.
    pub async fn refresh_environment(&mut self) -> Result<bool> {
        let Environment::Windows(emulator) = &self.env else {
            return Ok(self.env.is_running().await?);
        };
        match emulator.query().await {
            Ok(WindowsStatus::Ready(target)) => {
                self.update_target(&Target::Windows(target)).await?;
                Ok(true)
            }
            status => {
                self.disconnect();
                Ok(status? != WindowsStatus::Stopped)
            }
        }
    }

    pub async fn stop_env(&mut self) -> Result<()> {
        self.disconnect();
        if matches!(self.env, Environment::Windows(_)) && !self.refresh_environment().await? {
            return Ok(());
        }
        if let Environment::Waydroid(session) = &self.env
            && let Some(address) = session.active_address().await?
        {
            self.lock_adb(&address).await?;
        }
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
        let target = self.ensure_running(may_start, started_env).await?;
        // A newly started Waydroid session may have no surface to capture until the game opens.
        if may_start.game
            && self.uses_adb_for_game()
            && let (Environment::Waydroid(waydroid), Target::Waydroid { address, .. }) =
                (&self.env, &target)
        {
            waydroid
                .game(address, self.spec.client_type.to_package(), true)
                .await?;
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
        let connection = connect_to(&self.spec, &target)?;
        let loaded = self.load().await?;
        if loaded.state == State::New {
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
        if self.connected().is_some() {
            match self.env {
                Environment::Windows(_) => {
                    self.refresh_environment().await?;
                }
                Environment::Waydroid(_) => {
                    self.ensure_running(MayStart::default(), &mut false).await?;
                }
                _ => {}
            }
        }
        loop {
            let retry = self.connected().is_some();
            let loaded = match self.connected() {
                Some(loaded) => loaded,
                None => {
                    let nothing = MayStart::default();
                    self.prepare(nothing, &mut false, &mut |_| {}).await?
                }
            };
            match listen(&mut loaded.events, &mut |_| {}, call(&mut loaded.worker)).await {
                Err(error) if !matches!(error, WorkerError::Rejected(Rejected::OutsideFrame)) => {
                    loaded.state = State::Broken;
                    if !retry {
                        return Err(error.into());
                    }
                }
                result => return Ok(result?),
            }
        }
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

    /// Returns the worker if it can still be used, or starts another one.
    async fn load(&mut self) -> Result<&mut Loaded> {
        if let Some(loaded) = &mut self.loaded
            && (loaded.state == State::Broken || loaded.worker.is_lost())
        {
            // The next one uses the same log file.
            self.unload().await;
        }
        match &mut self.loaded {
            Some(loaded) => Ok(loaded),
            loaded => {
                let (worker, events) = self
                    .launcher
                    .launch(&self.spec.core, &self.user_dir, self.reporter.handler())
                    .await?;
                Ok(loaded.insert(Loaded {
                    worker,
                    events,
                    state: State::New,
                }))
            }
        }
    }
}

impl Loaded {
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
