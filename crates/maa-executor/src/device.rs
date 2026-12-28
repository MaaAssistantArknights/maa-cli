use std::path::{Path, PathBuf};

use maa_run_types::{GenericController, MaaFw, WaydroidController};
use maa_worker::{Frame, Launcher};
use tokio::sync::oneshot::error::TryRecvError;

use crate::{
    DeviceKind, DeviceSpec, Events, Run, RunPlan,
    control::{Control, DeviceLock},
    env::{Environment, ldplayer_address},
    error::{Error, Result},
    report::Reporter,
    run::{self, Running},
};

/// The entry point for opening devices. A program needs only one.
#[derive(Clone, Debug)]
pub struct Executor {
    /// The launcher for the processes that run MaaCore.
    pub launcher: Launcher,
    /// The directory for the state of all devices.
    ///
    /// Each device gets its own directory in `devices`, which contains its lock and the logs and
    /// caches of MaaCore. Programs that use different state directories do not notice each other's
    /// locks.
    pub state_dir: PathBuf,
    /// The HTTP client that sends the reports.
    pub agent: reqwest::Client,
}

impl Executor {
    /// Opens a device and locks it, so that no other program can control it.
    ///
    /// This returns immediately. MaaCore is loaded when it is needed for the first time.
    /// For `MuMu` and Waydroid, the ADB address is locked once it is known. An operation can
    /// still fail with [`Error::InUse`] if another program already controls that address.
    ///
    /// # Errors
    ///
    /// - [`Error::InUse`]: Another program controls the device.
    /// - [`Error::InvalidSpec`]: A required controller setting is missing or invalid.
    /// - [`Error::Env`]: The environment is unsupported or its settings are invalid.
    /// - [`Error::Lock`]: The directory of the device could not be created or locked.
    pub fn open(&self, spec: DeviceSpec) -> Result<Device> {
        let env = checked_environment(&spec)?;
        self.lock(spec, env)
    }

    pub(crate) fn lock(&self, spec: DeviceSpec, env: Environment) -> Result<Device> {
        let user_dir = device_dir(&self.state_dir, &spec.device);
        let lock = DeviceLock::new(&user_dir)?;
        // UInput can affect the entire host, even across different display sockets.
        let display_lock = matches!(spec.device, DeviceKind::Waydroid {
            controller: WaydroidController::MaaFw { .. },
            ..
        })
        .then(|| DeviceLock::new(&address_dir(&self.state_dir, LINUX_DISPLAY)))
        .transpose()?;

        let control = Control {
            spec,
            env,
            launcher: self.launcher.clone(),
            user_dir,
            reporter: Reporter::new(self.agent.clone()),
            loaded: None,
            adb_lock: None,
            _display_lock: display_lock,
            _lock: lock,
        };
        Ok(Device {
            control: Some(Box::new(control)),
            run: None,
        })
    }
}

/// Checks everything that does not depend on the state of the device.
///
/// [`Executor::open`](crate::Executor::open) does this as well.
///
/// # Errors
///
/// - [`Error::InvalidSpec`]: A required controller setting is missing or invalid.
/// - [`Error::Env`]: The environment is unsupported or its settings are invalid.
pub fn check_device(spec: &DeviceSpec) -> Result<()> {
    checked_environment(spec).map(drop)
}

fn checked_environment(spec: &DeviceSpec) -> Result<Environment> {
    let address = match &spec.device {
        DeviceKind::Generic {
            controller: GenericController::Adb(adb),
        } => Some(&adb.adb.address),
        DeviceKind::Avd { adb, .. } => Some(&adb.address),
        DeviceKind::PlayCover(play) => Some(&play.address),
        DeviceKind::Generic {
            controller: GenericController::MaaFw(MaaFw::Linux { control, .. }),
        } if control.uses_wlr() && control.wayland_display.as_deref().is_none_or(str::is_empty) => {
            return Err(Error::InvalidSpec("Wlr requires a Wayland display"));
        }
        _ => None,
    };
    if address.is_some_and(String::is_empty) {
        return Err(Error::InvalidSpec("the address is missing"));
    }
    Ok(Environment::new(spec)?)
}

/// A device that no other program can control.
///
/// During a run, all methods except [`close`](Self::close) return [`Error::Busy`].
/// [`screenshot`](Self::screenshot) and [`click`](Self::click) never start the environment, but
/// fail if it is not running.
///
/// Call [`close`](Self::close) at the end. Dropping the `Device` interrupts a run, kills the worker
/// and may lose the last reports.
///
/// Everything must be called within a Tokio runtime with I/O and time enabled.
///
/// # Cancel safety
///
/// The future of any operation can be dropped to cancel it. The device can still be used
/// afterwards. The exception is [`close`](Self::close): dropping its future is like dropping the
/// `Device`.
pub struct Device {
    /// The means to control the device, or `None` during a run.
    control: Option<Box<Control>>,
    run: Option<Running>,
}

impl Device {
    /// Starts to execute a plan, and returns immediately.
    ///
    /// Errors that occur during the run are part of its [`RunStatus`](crate::RunStatus).
    pub fn run(&mut self, plan: RunPlan) -> Result<(Run, Events)> {
        self.idle()?;
        let control = self.control.take().ok_or(Error::Interrupted)?;
        let (run, events, running) = run::start(control, plan);
        self.run = Some(running);
        Ok((run, events))
    }

    /// Takes a new screenshot.
    pub async fn screenshot(&mut self) -> Result<Frame> {
        let control = self.idle()?;
        control.call(|worker| Box::pin(worker.screenshot())).await
    }

    /// Clicks the pixel at this position of a [`Frame`].
    ///
    /// If the previous connection does not work any more, this connects again and repeats the
    /// click. The device can receive it twice if the connection breaks in the middle of a click.
    pub async fn click(&mut self, x: i32, y: i32) -> Result<()> {
        let control = self.idle()?;
        control.call(|worker| Box::pin(worker.click(x, y))).await
    }

    /// Returns whether there is a connection that the next operation can use.
    ///
    /// There is none if MaaCore was not needed yet, or if the last task or operation has failed.
    /// The connection may have been lost since it was last used, which only the next operation
    /// notices.
    pub fn is_connected(&mut self) -> bool {
        self.idle()
            .is_ok_and(|control| control.connected().is_some())
    }

    /// Closes the device.
    ///
    /// This cancels a run in progress and waits for its end, sends the last reports, shuts MaaCore
    /// down and unlocks the device.
    pub async fn close(mut self) {
        if let Some(run) = &mut self.run {
            run.cancel();
            self.control = (&mut run.control).await.ok();
        }
        if let Some(control) = self.control.take() {
            control.close().await;
        }
    }

    /// Returns the means to control the device, unless a run is in progress.
    fn idle(&mut self) -> Result<&mut Control> {
        if let Some(run) = &mut self.run {
            match run.control.try_recv() {
                Ok(control) => {
                    self.control = Some(control);
                    self.run = None;
                }
                Err(TryRecvError::Empty) => return Err(Error::Busy),
                Err(TryRecvError::Closed) => return Err(Error::Interrupted),
            }
        }
        self.control.as_deref_mut().ok_or(Error::Interrupted)
    }
}

const LINUX_DISPLAY: &str = "linux-display";

/// Returns the shared lock and log directory of a device, independent of the controller.
pub fn device_dir(state_dir: &Path, device: &DeviceKind) -> PathBuf {
    let name = match device {
        DeviceKind::Generic {
            controller: GenericController::Adb(adb),
        } => dir_name(&adb.adb.address),
        DeviceKind::Generic {
            controller: GenericController::MaaFw(MaaFw::Linux { .. }),
        } => LINUX_DISPLAY.to_owned(),
        DeviceKind::Generic {
            controller: GenericController::MaaFw(MaaFw::AndroidNative(native)),
        } => format!("android-display-{}", native.display_id),
        DeviceKind::Avd { adb, .. } => dir_name(&adb.address),
        DeviceKind::PlayCover(play) => dir_name(&play.address),
        DeviceKind::MuMu { instance, .. } => format!("mumu-{}", instance.index),
        DeviceKind::LdPlayer { instance, .. } => dir_name(&ldplayer_address(instance.index)),
        DeviceKind::Waydroid { .. } => "waydroid".to_owned(),
    };
    state_dir.join("devices").join(name)
}

/// Returns the same directory for a known address, including the v1 Waydroid key.
pub fn address_dir(state_dir: &Path, address: &str) -> PathBuf {
    state_dir.join("devices").join(dir_name(address))
}

/// Returns the name of the directory for the device with this address.
///
/// The name is the same for the same device as far as the address tells. Nothing else is part of
/// it, because two programs that use different settings must not control the device at the same
/// time.
pub(crate) fn dir_name(address: &str) -> String {
    // adb lists an emulator by the port of its console, which is followed by the one for adb.
    let console = address.strip_prefix("emulator-");
    let port = console.and_then(|port| port.parse::<u16>().ok()?.checked_add(1));
    let address = match (port, address.strip_prefix("localhost:")) {
        (Some(port), _) => format!("127.0.0.1:{port}"),
        (_, Some(port)) => format!("127.0.0.1:{port}"),
        _ => address.to_owned(),
    };
    if matches!(address.as_str(), "." | "..") {
        return address.replace('.', "_");
    }
    address.replace(
        |c: char| !c.is_ascii_alphanumeric() && !matches!(c, '.' | '-' | '_'),
        "_",
    )
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_worker::fake::IMAGE;

    use super::*;
    use crate::{
        Outcome, Phase,
        testing::{Program, execute, outcome, plan, spec, wait_for_task, wait_until},
    };

    #[test]
    fn same_name_for_the_same_device() {
        for (address, name) in [
            ("127.0.0.1:5555", "127.0.0.1_5555"),
            ("localhost:5555", "127.0.0.1_5555"),
            ("emulator-5554", "127.0.0.1_5555"),
            ("emulator-x", "emulator-x"),
            ("192.168.1.2:5555", "192.168.1.2_5555"),
            ("../a b", ".._a_b"),
        ] {
            assert_eq!(dir_name(address), name);
        }
    }

    #[test]
    fn windows_emulator_locks() {
        let root = Path::new("state");
        let mumu = crate::testing::windows_device(true, 3);
        let ld = crate::testing::windows_device(false, 1);
        assert_eq!(device_dir(root, &mumu), root.join("devices/mumu-3"));
        assert_eq!(device_dir(root, &ld), address_dir(root, "127.0.0.1:5557"));
    }

    #[test]
    fn invalid_spec() {
        assert!(matches!(
            check_device(&spec("")),
            Err(Error::InvalidSpec(_))
        ));
    }

    #[test]
    fn avd_address() {
        for (address, valid) in [
            ("emulator-5554", true),
            ("emulator-5555", false),
            ("127.0.0.1:5555", false),
            ("", false),
        ] {
            let mut spec = spec(address);
            spec.device = DeviceKind::Avd {
                adb: maa_run_types::AdbConnection {
                    adb_path: "adb".into(),
                    address: address.into(),
                    adb_lite: false,
                },
                launch: Some(maa_run_types::AvdLaunch {
                    name: "demo".to_owned(),
                    emulator: "emulator".to_owned(),
                    args: vec![],
                }),
                controller: maa_run_types::AvdController::Adb {
                    touch_mode: Default::default(),
                },
            };
            assert_eq!(check_device(&spec).is_ok(), valid, "{address}");
        }
    }

    #[tokio::test]
    async fn locked_while_open() {
        let program = Program::new();
        let device = program.open("localhost:5555");
        let _other = program.open("localhost:5557");
        let again = || program.executor.open(spec("emulator-5554"));
        assert!(matches!(again(), Err(Error::InUse)));
        device.close().await;
        drop(again().unwrap());
        drop(again().unwrap());
    }

    #[tokio::test]
    async fn screenshot_and_click() {
        let program = Program::new();
        let mut device = program.open("good");
        // In another task, as a daemon does it.
        let mut device = tokio::spawn(async move {
            assert_eq!(device.screenshot().await.unwrap().png(), IMAGE);
            device.click(640, 360).await.unwrap();
            device
        })
        .await
        .unwrap();
        // This says nothing about the connection.
        assert!(device.click(1280, 0).await.is_err());
        device.screenshot().await.unwrap();
        assert_eq!(program.take_calls("good"), [
            "load",
            "connect good",
            "screencap",
            "click 640 360",
            "screencap"
        ]);

        // A failure can have something to do with it.
        assert!(device.click(0, 0).await.is_err());
        assert_eq!(program.take_calls("good"), [
            "click 0 0",
            "load",
            "connect good",
            "click 0 0"
        ]);
        device.close().await;
    }

    #[tokio::test]
    async fn abandoned_operation() {
        let program = Program::new();
        let core_lock = program.executor.state_dir.join("core.lock");
        std::fs::write(&core_lock, "").unwrap();
        let mut spec = spec("hang");
        spec.core.locks = vec![core_lock.clone()];
        let mut device = program.executor.open(spec).unwrap();
        tokio::select! {
            result = device.screenshot() => panic!("{:?}", result.map(drop)),
            () = wait_until(|| program.calls("hang").contains("connect")) => {}
        }
        // It is not stuck, but starts again.
        let plan = plan(&[("", &["a"])]);
        let (run, _) = device.run(plan).unwrap();
        wait_until(|| program.calls("hang").matches("connect").count() == 2).await;
        run.cancel();
        run.wait().await.unwrap();
        // Give up again while this waits for the end of the process.
        tokio::select! {
            biased;
            result = device.screenshot() => panic!("{:?}", result.map(drop)),
            () = tokio::task::yield_now() => {}
        }
        device.close().await;
        // The device is not unlocked before the last process has ended, which held this lock.
        std::fs::File::open(core_lock).unwrap().try_lock().unwrap();
    }

    #[tokio::test]
    async fn worker_ended_in_the_meantime() {
        let program = Program::new();
        let mut device = program.open("good");
        let end_worker = async |device: &mut Device| {
            let control = device.idle().unwrap();
            let worker = &mut control.loaded.as_mut().unwrap().worker;
            // An abandoned operation kills it.
            let connection =
                crate::connection::connect_to(&spec("hang"), &crate::env::Target::Fixed).unwrap();
            tokio::select! {
                result = worker.connect(&connection) => panic!("{result:?}"),
                () = tokio::task::yield_now() => {}
            }
            assert!(worker.is_lost());
        };
        for _ in 0..2 {
            let status = execute(&mut device, plan(&[("", &["a"])])).await;
            assert_eq!(outcome(&status), Outcome::Succeeded);
            end_worker(&mut device).await;
        }
        device.screenshot().await.unwrap();
        device.close().await;
    }

    #[tokio::test]
    async fn busy_during_a_run() {
        let program = Program::new();
        let mut device = program.open("good");
        let (run, mut events) = device.run(plan(&[("", &["long"])])).unwrap();
        wait_for_task(&mut events, 0).await;
        assert!(matches!(device.run(plan(&[])), Err(Error::Busy)));
        assert!(matches!(device.screenshot().await, Err(Error::Busy)));
        assert!(matches!(device.click(0, 0).await, Err(Error::Busy)));

        // It goes on even if nobody is interested, until it is cancelled by this.
        drop(events);
        let status = tokio::join!(device.close(), run.wait()).1.unwrap();
        assert_eq!(outcome(&status), Outcome::Cancelled);
        program.open("good");
    }

    #[tokio::test]
    async fn run_without_audience() {
        let program = Program::new();
        let mut device = program.open("good");
        drop(device.run(plan(&[("", &["a", "b"])])).unwrap());
        while let Err(error) = device.screenshot().await {
            assert!(matches!(error, Error::Busy));
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let calls = program.take_calls("good");
        assert_eq!(calls[calls.len() - 5..], [
            "append a",
            "start",
            "append b",
            "start",
            "screencap"
        ]);
        let status = execute(&mut device, plan(&[("", &["a"])])).await;
        assert_eq!(outcome(&status), Outcome::Succeeded);
        device.close().await;
    }

    #[tokio::test]
    async fn interrupted_by_dropping_the_device() {
        let program = Program::new();
        let mut device = program.open("good");
        let (run, mut events) = device.run(plan(&[("", &["long"])])).unwrap();
        wait_for_task(&mut events, 0).await;
        drop(device);
        assert!(matches!(run.wait().await, Err(Error::Interrupted)));
        while let Some(event) = events.recv().await {
            assert!(!matches!(event, crate::Event::Phase(Phase::Finished(_))));
        }
        assert_eq!(run.status().phase, Phase::Running);
        program.open("good");
    }
}
