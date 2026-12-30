use std::{io::ErrorKind, net::Ipv4Addr, time::Duration};

use log::{debug, info};
use maa_run_types::{
    AdbConnection, AdbTouchMode, AvdController, AvdLaunch, Connection, Controller,
};
use maa_types::ClientType;
use tokio::{
    net::TcpStream,
    time::{sleep, timeout},
};

use super::{
    AVD_STOP_LIMIT, CloseAction, DeviceBackend, EMULATOR_START_LIMIT, EnvError, QUERY_LIMIT,
    Result, Step, limited,
    process::{Process, Programs, run},
};

const POLL_INTERVAL: Duration = Duration::from_millis(500);
const CONNECT_LIMIT: Duration = Duration::from_secs(1);

pub(crate) struct Avd {
    programs: Programs,
    client_type: ClientType,
    adb: AdbConnection,
    controller: AvdController,
    launch: AvdLaunch,
    port: u16,
}

impl DeviceBackend for Avd {
    fn connection(&self) -> Step<'_, Connection> {
        Box::pin(async {
            limited(QUERY_LIMIT, "the AVD name", self.check_name()).await?;
            Ok(self.params())
        })
    }

    fn ensure_env<'a>(&'a self, allow_start: bool, started: &'a mut bool) -> Step<'a, Connection> {
        Box::pin(async move {
            let running = self.ensure_running(allow_start, started);
            limited(EMULATOR_START_LIMIT, "the AVD to boot", running).await?;
            Ok(self.params())
        })
    }

    fn close_game(&self) -> Step<'_, (Connection, CloseAction)> {
        Box::pin(async {
            if !limited(QUERY_LIMIT, "the AVD status", self.is_running()).await? {
                return Err(EnvError::NotRunning(format!(
                    "the AVD {}",
                    self.launch.name
                )));
            }
            Ok((self.params(), CloseAction::MaaCore))
        })
    }

    fn stop_env(&self) -> Step<'_> {
        Box::pin(limited(AVD_STOP_LIMIT, "the AVD to stop", self.stop()))
    }
}

pub(super) fn connection(
    client_type: ClientType,
    endpoint: &AdbConnection,
    controller: &AvdController,
) -> Connection {
    let endpoint = endpoint.clone();
    let controller = match controller {
        AvdController::ModAvd { root: Some(root) } => Controller::ModAvd {
            adb: endpoint,
            root: root.clone(),
        },
        AvdController::ModAvd { root: None } => {
            super::adb(endpoint, "ModAVD", AdbTouchMode::MaaTouch)
        }
        AvdController::Adb { touch_mode } => super::adb(endpoint, "ModAVD", *touch_mode),
    };
    Connection {
        client_type,
        controller,
    }
}

impl Avd {
    pub fn new(
        programs: Programs,
        adb: &AdbConnection,
        launch: &AvdLaunch,
        controller: &AvdController,
        client_type: ClientType,
    ) -> Result<Self> {
        let port = AvdLaunch::port(&adb.address)
            .map_err(|reason| EnvError::Unsupported(reason.to_owned()))?;
        Ok(Self {
            programs,
            client_type,
            adb: adb.clone(),
            launch: launch.clone(),
            controller: controller.clone(),
            port,
        })
    }

    fn params(&self) -> Connection {
        connection(self.client_type, &self.adb, &self.controller)
    }

    async fn adb(&self, args: &[&str]) -> Result<String> {
        let mut command = (self.programs)(&self.adb.adb_path);
        command.args(["-s", &self.adb.address]).args(args);
        run(command).await
    }

    /// Returns whether the AVD is running, even if Android still boots.
    ///
    /// Fails if another AVD uses the port.
    async fn is_running(&self) -> Result<bool> {
        if !is_listening(self.port).await {
            return Ok(false);
        }
        self.check_name().await?;
        Ok(true)
    }

    async fn check_name(&self) -> Result<()> {
        // This uses the console, too. Unlike the list of devices, it does not depend on whether the
        // server of adb has already found the emulator.
        let output = self.adb(&["emu", "avd", "name"]).await?;
        let name = output.lines().next().unwrap_or_default();
        if name != self.launch.name {
            return Err(EnvError::OtherAvd {
                address: self.adb.address.clone(),
                expected: self.launch.name.clone(),
                actual: name.to_owned(),
            });
        }
        Ok(())
    }

    async fn has_booted(&self) -> Result<bool> {
        match self.adb(&["shell", "getprop", "sys.boot_completed"]).await {
            Ok(boot) => Ok(boot.trim() == "1"),
            // adb finds the device later than the console, and it is offline at first.
            Err(EnvError::Failed { output, .. }) => {
                debug!("AVD {} is not ready: {output}", self.launch.name);
                Ok(false)
            }
            Err(error) => Err(error),
        }
    }

    async fn ensure_running(&self, start: bool, started: &mut bool) -> Result<()> {
        let mut process = None;
        if !self.is_running().await? {
            if !start {
                return Err(EnvError::NotRunning(format!(
                    "the AVD {}",
                    self.launch.name
                )));
            }
            info!("Starting AVD {}", self.launch.name);
            let mut command = (self.programs)(&self.launch.emulator);
            command.args(["-avd", &self.launch.name, "-port", &self.port.to_string()]);
            if !self.launch.args.iter().any(|arg| arg == "-gpu") {
                // Without a window, auto uses software, but host hangs on Linux without X.
                let no_display = cfg!(target_os = "linux")
                    && std::env::var_os("DISPLAY").is_none_or(|s| s.is_empty());
                command.args(["-gpu", if no_display { "auto" } else { "host" }]);
            }
            command.args(&self.launch.args);
            process = Some(Process::spawn(command)?);
            *started = true;
        }
        while !(self.is_running().await? && self.has_booted().await?) {
            let exited = match &mut process {
                Some(process) => process.exit_status()?,
                None => None,
            };
            if let Some(status) = exited
                && let Some(process) = process.take()
            {
                *started = false;
                return Err(process.failed(status));
            }
            sleep(POLL_INTERVAL).await;
        }
        Ok(())
    }

    async fn stop(&self) -> Result<()> {
        if self.is_running().await? {
            info!("Stopping AVD {}", self.launch.name);
            self.adb(&["emu", "kill"]).await?;
            // The emulator still has to save its snapshot before it exits.
            while is_listening(self.port).await {
                sleep(POLL_INTERVAL).await;
            }
        }
        Ok(())
    }
}

/// Returns whether a program uses this port.
///
/// Only a refused connection means that there is none. An emulator that saves its snapshot does not
/// accept connections, and resets them when it exits.
async fn is_listening(port: u16) -> bool {
    let connection = TcpStream::connect((Ipv4Addr::LOCALHOST, port));
    let result = timeout(CONNECT_LIMIT, connection).await;
    !matches!(result, Ok(Err(error)) if error.kind() == ErrorKind::ConnectionRefused)
}

#[cfg(all(test, unix))]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{fs, io, net::TcpListener, path::Path};

    use super::*;
    use crate::env::process::tests::script;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// The port must not be one that the system may assign to a test that runs at the same time.
    fn fake(dir: &Path, port: u16) -> Avd {
        let programs = script(
            dir,
            r#"
echo "$0 $*" >> calls
case "$0 $*" in
    emulator*) test ! -f fail || { echo "already running" >&2; exit 1; }
               touch started
               for i in 1 2 3 4 5; do test ! -f killed || exit 0; sleep 1; done ;;
    *'emu avd name') cat name; echo OK ;;
    *'getprop sys.boot_completed')
        if ! test -f seen; then touch seen; echo "error: device '$2' not found" >&2; exit 1; fi
        if ! test -f boot; then touch boot; echo 'error: device offline' >&2; exit 1; fi
        echo 1 ;;
    *'emu kill') touch killed ;;
    *) exit 2 ;;
esac
"#,
        );
        Avd {
            programs,
            client_type: ClientType::YoStarEN,
            adb: AdbConnection {
                adb_path: "adb".into(),
                address: format!("emulator-{port}"),
                adb_lite: false,
            },
            controller: AvdController::ModAvd { root: None },
            launch: AvdLaunch {
                emulator: "emulator".to_owned(),
                args: vec!["-no-window".to_owned()],
                name: "demo".to_owned(),
            },
            port,
        }
    }

    #[tokio::test]
    async fn another_avd_takes_the_port() -> TestResult {
        use crate::{
            Error,
            testing::{Program, execute, plan, spec},
        };

        let dir = tempfile::tempdir()?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let avd = fake(dir.path(), listener.local_addr()?.port());
        let program = Program::new();
        let mut device = program
            .executor
            .lock(spec(&avd.adb.address), Box::new(avd))?;
        let name = dir.path().join("name");
        fs::write(&name, "demo\n")?;
        let status = execute(&mut device, plan(&[("", &["a"])])).await;
        assert!(status.errors.is_empty());
        assert!(!dir.path().join("seen").exists());
        for close_game in [false, true] {
            fs::write(&name, "demo\n")?;
            device.screenshot().await?;
            fs::write(&name, "other\n")?;
            let mut run = plan(&[]);
            run.environment.start = !close_game;
            run.close_game = close_game;
            let status = execute(&mut device, run).await;
            assert!(status.errors[0].message.contains("found `other`"));
            assert!(matches!(
                device.click(640, 360).await,
                Err(Error::Env(EnvError::OtherAvd { .. }))
            ));
        }
        device.close().await;
        Ok(())
    }

    #[tokio::test]
    async fn lifecycle() -> TestResult {
        let dir = tempfile::tempdir()?;
        let dir = dir.path();
        let port = 20554;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let avd = fake(dir, port);
        fs::write(dir.join("name"), "other\n")?;
        for result in [avd.stop().await, avd.ensure_running(true, &mut false).await] {
            assert!(matches!(result, Err(EnvError::OtherAvd { .. })));
        }
        assert!(!dir.join("killed").exists());
        drop(listener);
        // A process that another test starts at this moment inherits the listener, and only closes
        // it when it executes its program.
        timeout(Duration::from_secs(10), async {
            while is_listening(port).await {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await?;
        assert!(matches!(
            avd.ensure_running(false, &mut false).await,
            Err(EnvError::NotRunning(_))
        ));
        avd.stop().await?;
        assert!(!dir.join("started").exists());

        fs::write(dir.join("name"), "demo\n")?;
        let serve = async {
            while !dir.join("started").exists() {
                sleep(Duration::from_millis(10)).await;
            }
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
            while !dir.join("killed").exists() {
                sleep(Duration::from_millis(10)).await;
            }
            sleep(Duration::from_millis(100)).await;
            drop(listener);
            Ok::<_, io::Error>(())
        };
        let run = async {
            for expected in [true, false] {
                let mut started = false;
                avd.ensure_running(true, &mut started).await?;
                assert_eq!(started, expected);
            }
            avd.stop().await?;
            assert!(!is_listening(port).await);
            Ok::<_, EnvError>(())
        };
        let (result, server) =
            timeout(Duration::from_secs(10), async { tokio::join!(run, serve) }).await?;
        result?;
        server?;
        let calls = fs::read_to_string(dir.join("calls"))?;
        assert_eq!(calls.matches("emulator -avd").count(), 1);
        let gpu = match std::env::consts::OS {
            "linux" if std::env::var_os("DISPLAY").unwrap_or_default().is_empty() => "auto",
            _ => "host",
        };
        let start = format!("emulator -avd demo -port {port} -gpu {gpu} -no-window\n");
        assert!(calls.contains(&start));
        assert!(calls.ends_with(&format!("adb -s emulator-{port} emu kill\n")));
        Ok(())
    }

    #[tokio::test]
    async fn failed_start() -> TestResult {
        let dir = tempfile::tempdir()?;
        let mut avd = fake(dir.path(), 20556);
        avd.launch
            .args
            .extend(["-gpu".to_owned(), "software".to_owned()]);
        fs::write(dir.path().join("fail"), [])?;
        let mut started = false;
        let result = timeout(
            Duration::from_secs(3),
            avd.ensure_running(true, &mut started),
        )
        .await?;
        assert!(
            matches!(result, Err(EnvError::Failed { output, .. }) if output == "already running")
        );
        assert!(!started);
        let calls = fs::read_to_string(dir.path().join("calls"))?;
        assert_eq!(calls.matches("-gpu").count(), 1);
        assert!(calls.contains("-gpu software\n"));
        Ok(())
    }
}
