use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use maa_worker::{Frame, Launcher};
use tokio::sync::oneshot::error::TryRecvError;

use crate::{
    DeviceSpec, Env, Events, Finish, Run, RunOptions, RunPlan, SessionPlan, TaskPlan,
    control::{Control, DeviceLock},
    env::Environment,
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
    pub agent: ureq::Agent,
}

impl Executor {
    /// Opens a device and locks it, so that no other program can control it.
    ///
    /// This returns immediately. MaaCore is loaded when it is needed for the first time.
    ///
    /// # Errors
    ///
    /// - [`Error::InUse`]: Another program controls the device.
    /// - [`Error::InvalidSpec`]: The address is missing or must not be set.
    /// - [`Error::Env`]: The environment is not available on this operating system.
    /// - [`Error::Lock`]: The directory of the device could not be created or locked.
    pub fn open(&self, spec: DeviceSpec) -> Result<Device> {
        let address = spec.connection.address.as_str();
        match (spec.env, address.is_empty()) {
            (Some(Env::Waydroid), false) => {
                return Err(Error::InvalidSpec(
                    "Waydroid chooses the address, so it cannot be set",
                ));
            }
            (None | Some(Env::PlayCover), true) => {
                return Err(Error::InvalidSpec("the address is missing"));
            }
            _ => {}
        }
        let env = Environment::new(&spec)?;
        self.lock(spec, env)
    }

    pub(crate) fn lock(&self, spec: DeviceSpec, env: Environment) -> Result<Device> {
        let user_dir = device_dir(&self.state_dir, spec.env, &spec.connection.address);
        let lock = DeviceLock::new(&user_dir)?;

        let env = Arc::new(env);
        let control = Control {
            spec,
            env: env.clone(),
            launcher: self.launcher.clone(),
            user_dir,
            reporter: Reporter::new(self.agent.clone()),
            loaded: None,
            _lock: lock,
        };
        Ok(Device {
            env,
            control: Some(Box::new(control)),
            run: None,
        })
    }
}

/// A device that no other program can control.
///
/// During a run, all methods except [`is_env_running`](Self::is_env_running) and
/// [`close`](Self::close) return [`Error::Busy`]. [`screenshot`](Self::screenshot),
/// [`click`](Self::click) and single tasks never start the environment, but fail if it is not
/// running.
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
    env: Arc<Environment>,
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

    /// Starts to execute a single task, and returns immediately.
    ///
    /// Unlike [`run`](Self::run), this neither starts the environment nor closes anything
    /// afterwards.
    pub fn run_task(&mut self, task: TaskPlan, options: RunOptions) -> Result<(Run, Events)> {
        self.run(RunPlan {
            start_env: false,
            sessions: vec![SessionPlan {
                name: None,
                login: None,
                tasks: vec![task],
            }],
            finish: Finish::KeepRunning,
            options,
        })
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

    /// Starts the environment unless it is running, and waits until it has finished starting.
    pub async fn start_env(&mut self) -> Result<()> {
        let control = self.idle()?;
        let mut started = false;
        let result = control.env.ensure_running(true, &mut started).await;
        if started {
            control.disconnect();
        }
        result?;
        Ok(())
    }

    /// Stops the environment if it is running. Only [`Env::Waydroid`] supports this.
    pub async fn stop_env(&mut self) -> Result<()> {
        let control = self.idle()?;
        control.disconnect();
        control.env.stop().await?;
        Ok(())
    }

    /// Returns whether the environment is running, even if MaaCore cannot connect to it yet.
    ///
    /// This is always true if the user takes care of the environment.
    pub async fn is_env_running(&self) -> Result<bool> {
        Ok(self.env.is_running().await?)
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

/// Returns the directory of a device in the directory for the state of all devices.
///
/// The address is ignored for [`Env::Waydroid`].
pub fn device_dir(state_dir: &Path, env: Option<Env>, address: &str) -> PathBuf {
    let name = match env {
        Some(Env::Waydroid) => "waydroid".to_owned(),
        _ => dir_name(address),
    };
    state_dir.join("devices").join(name)
}

/// Returns the name of the directory for the device with this address.
///
/// The name is the same for the same device as far as the address tells. Nothing else is part of
/// it, because two programs that use different settings must not control the device at the same
/// time.
fn dir_name(address: &str) -> String {
    // adb lists an emulator by the port of its console, which is followed by the one for adb.
    let console = address.strip_prefix("emulator-");
    let port = console.and_then(|port| port.parse::<u16>().ok()?.checked_add(1));
    let address = match (port, address.strip_prefix("localhost:")) {
        (Some(port), _) => format!("127.0.0.1:{port}"),
        (_, Some(port)) => format!("127.0.0.1:{port}"),
        _ => address.to_owned(),
    };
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
    fn invalid_spec() {
        let program = Program::new();
        for (address, env) in [
            ("", None),
            ("", Some(Env::PlayCover)),
            ("127.0.0.1:5555", Some(Env::Waydroid)),
        ] {
            let spec = DeviceSpec {
                env,
                ..spec(address)
            };
            assert!(matches!(
                program.executor.open(spec),
                Err(Error::InvalidSpec(_))
            ));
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
            let connection = spec("hang").connection;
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
        assert!(matches!(device.start_env().await, Err(Error::Busy)));
        assert!(matches!(device.stop_env().await, Err(Error::Busy)));
        assert!(device.is_env_running().await.unwrap());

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
