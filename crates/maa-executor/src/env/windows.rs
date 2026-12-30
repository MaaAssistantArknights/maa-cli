use std::{num::NonZeroU32, time::Duration};

use maa_run_types::{
    AdbConnection, AdbTouchMode, Connection, Controller, LdPlayerController, MuMuController,
    WindowsInstance,
};
use maa_types::ClientType;
use tokio::time::sleep;

use super::{
    DeviceBackend, EMULATOR_START_LIMIT, EnvError, QUERY_LIMIT, Result, STOP_LIMIT, Step, limited,
    process::{Programs, run},
};

const POLL: Duration = Duration::from_millis(500);

fn endpoint(instance: &WindowsInstance, address: String) -> AdbConnection {
    AdbConnection {
        adb_path: instance.adb_path.clone(),
        address,
        adb_lite: instance.adb_lite,
    }
}

fn not_running(instance: &WindowsInstance) -> EnvError {
    EnvError::NotRunning(format!("{} instance {}", instance.manager, instance.index))
}

#[derive(Debug, PartialEq)]
enum Status<T> {
    Stopped,
    Starting(Option<T>),
    Ready(T),
}

async fn current<T>(
    instance: &WindowsInstance,
    status: impl Future<Output = Result<Status<T>>>,
    missing: &str,
) -> Result<T> {
    match limited(QUERY_LIMIT, "the emulator status", status).await? {
        Status::Ready(value) | Status::Starting(Some(value)) => Ok(value),
        Status::Stopped => Err(not_running(instance)),
        Status::Starting(None) => Err(EnvError::Manager(format!(
            "{} did not report {missing} for instance {}",
            instance.manager, instance.index
        ))),
    }
}

async fn boot<T, F: Future<Output = Result<Status<T>>>>(
    instance: &WindowsInstance,
    allow_start: bool,
    started: &mut bool,
    status: impl Fn() -> F,
    launch: impl Future<Output = Result<()>>,
) -> Result<T> {
    limited(EMULATOR_START_LIMIT, "the emulator to boot", async {
        let mut state = status().await?;
        if matches!(state, Status::Stopped) {
            if !allow_start {
                return Err(not_running(instance));
            }
            launch.await?;
            *started = true;
        }
        loop {
            if let Status::Ready(value) = state {
                return Ok(value);
            }
            sleep(POLL).await;
            state = status().await?;
        }
    })
    .await
}

async fn stop<T, F: Future<Output = Result<Status<T>>>>(
    status: impl Fn() -> F,
    shutdown: impl Future<Output = Result<()>>,
) -> Result<()> {
    let state = limited(QUERY_LIMIT, "the emulator status", status()).await?;
    if matches!(state, Status::Stopped) {
        return Ok(());
    }
    limited(STOP_LIMIT, "the emulator to stop", async {
        shutdown.await?;
        while !matches!(status().await?, Status::Stopped) {
            sleep(POLL).await;
        }
        Ok(())
    })
    .await
}

pub(super) struct MuMu {
    pub instance: WindowsInstance,
    pub controller: MuMuController,
    pub client_type: ClientType,
    pub programs: Programs,
}

impl DeviceBackend for MuMu {
    fn connection(&self) -> Step<'_, Connection> {
        Box::pin(async {
            let address = current(&self.instance, self.status(), "an ADB port").await?;
            Ok(self.at(address))
        })
    }

    fn ensure_env<'a>(&'a self, allow_start: bool, started: &'a mut bool) -> Step<'a, Connection> {
        Box::pin(async move {
            let query = || self.status();
            let launch = self.control("launch");
            let address = boot(&self.instance, allow_start, started, query, launch).await?;
            Ok(self.at(address))
        })
    }

    fn stop_env(&self) -> Step<'_> {
        Box::pin(stop(|| self.status(), self.control("shutdown")))
    }
}

impl MuMu {
    fn at(&self, address: String) -> Connection {
        let adb = endpoint(&self.instance, address);
        let controller = match self.controller {
            MuMuController::Adb { touch_mode } => super::adb(adb, "MuMuEmulator12", touch_mode),
            MuMuController::MuMu { touch_mode } => Controller::MuMu {
                adb,
                path: self.instance.path.clone(),
                index: self.instance.index,
                touch_mode,
            },
        };
        Connection {
            client_type: self.client_type,
            controller,
        }
    }

    async fn status(&self) -> Result<Status<String>> {
        let mut cmd = (self.programs)(&self.instance.manager);
        cmd.args(["info", "-v", &self.instance.index.to_string()]);
        mumu_status(&run(cmd).await?)
    }

    async fn control(&self, action: &str) -> Result<()> {
        let mut cmd = (self.programs)(&self.instance.manager);
        cmd.args(["control", "-v", &self.instance.index.to_string(), action]);
        let output = run(cmd).await?;
        if manager_json(&output)?["errcode"] != 0 {
            return Err(EnvError::Manager(output));
        }
        Ok(())
    }
}

fn manager_json(output: &str) -> Result<serde_json::Value> {
    serde_json::from_str(output)
        .map_err(|e| EnvError::Manager(format!("invalid MuMuManager response: {e}")))
}

fn mumu_status(output: &str) -> Result<Status<String>> {
    let info = manager_json(output)?;
    if info["error_code"] != 0 {
        return Err(EnvError::Manager(output.to_owned()));
    }
    match (
        info["is_process_started"].as_bool(),
        info["is_android_started"].as_bool(),
    ) {
        (Some(false), _) => Ok(Status::Stopped),
        (Some(true), Some(booted)) => {
            let host = info["adb_host_ip"].as_str().unwrap_or("127.0.0.1");
            let address = info["adb_port"]
                .as_u64()
                .filter(|p| (1..=65535).contains(p))
                .map(|port| format!("{host}:{port}"));
            if !booted {
                return Ok(Status::Starting(address));
            }
            address
                .map(Status::Ready)
                .ok_or_else(|| EnvError::Manager("MuMu did not report an ADB port".to_owned()))
        }
        _ => Err(EnvError::Manager(output.to_owned())),
    }
}

pub(super) struct LdPlayer {
    instance: WindowsInstance,
    controller: LdConnection,
    programs: Programs,
}

enum LdConnection {
    Adb(Connection),
    Enhanced {
        client_type: ClientType,
        touch_mode: AdbTouchMode,
    },
}

impl DeviceBackend for LdPlayer {
    fn connection(&self) -> Step<'_, Connection> {
        Box::pin(async {
            let pid = current(&self.instance, self.status(), "a player PID").await?;
            Ok(self.for_player(pid))
        })
    }

    fn ensure_env<'a>(&'a self, allow_start: bool, started: &'a mut bool) -> Step<'a, Connection> {
        Box::pin(async move {
            let query = || self.boot_status();
            let launch = self.control("launch");
            let pid = boot(&self.instance, allow_start, started, query, launch).await?;
            Ok(self.for_player(pid))
        })
    }

    fn stop_env(&self) -> Step<'_> {
        Box::pin(stop(|| self.status(), self.control("quit")))
    }
}

impl LdPlayer {
    pub(super) fn new(
        programs: Programs,
        instance: WindowsInstance,
        controller: LdPlayerController,
        client_type: ClientType,
    ) -> Self {
        let controller = match controller {
            LdPlayerController::Adb { touch_mode } => {
                let adb = endpoint(&instance, ldplayer_address(instance.index));
                LdConnection::Adb(Connection {
                    client_type,
                    controller: super::adb(adb, "LDPlayer", touch_mode),
                })
            }
            LdPlayerController::LdPlayer { touch_mode } => LdConnection::Enhanced {
                client_type,
                touch_mode,
            },
        };
        Self {
            programs,
            instance,
            controller,
        }
    }

    fn for_player(&self, pid: NonZeroU32) -> Connection {
        let instance = &self.instance;
        match &self.controller {
            LdConnection::Adb(connection) => connection.clone(),
            LdConnection::Enhanced {
                client_type,
                touch_mode,
            } => Connection {
                client_type: *client_type,
                controller: Controller::LdPlayer {
                    adb: endpoint(instance, ldplayer_address(instance.index)),
                    path: instance.path.clone(),
                    index: instance.index,
                    touch_mode: *touch_mode,
                    pid,
                },
            },
        }
    }

    async fn status(&self) -> Result<Status<NonZeroU32>> {
        let mut cmd = (self.programs)(&self.instance.manager);
        cmd.arg("list2");
        ld_status(&run(cmd).await?, self.instance.index)
    }

    async fn control(&self, action: &str) -> Result<()> {
        let mut cmd = (self.programs)(&self.instance.manager);
        cmd.args([action, "--index", &self.instance.index.to_string()]);
        run(cmd).await.map(drop)
    }

    async fn boot_status(&self) -> Result<Status<NonZeroU32>> {
        let status = self.status().await?;
        let Status::Ready(pid) = status else {
            return Ok(status);
        };
        let mut cmd = (self.programs)(&self.instance.adb_path);
        let address = ldplayer_address(self.instance.index);
        cmd.args(["-s", &address, "shell", "getprop", "sys.boot_completed"]);
        match run(cmd).await {
            Ok(boot) if boot.trim() == "1" => Ok(status),
            Ok(_) | Err(EnvError::Failed { .. }) => Ok(Status::Starting(Some(pid))),
            Err(error) => Err(error),
        }
    }
}

pub(crate) fn ldplayer_address(index: u16) -> String {
    format!("emulator-{}", 5554 + 2 * u32::from(index))
}

fn ld_status(output: &str, index: u16) -> Result<Status<NonZeroU32>> {
    for row in output.lines() {
        let fields: Vec<_> = row.split(',').map(str::trim).collect();
        if fields.first().and_then(|s| s.parse().ok()) != Some(index) {
            continue;
        }
        // list2: index, name, window, render window, Android started, player PID, VM PID.
        let [_, _, _, _, booted, pid, vm, ..] = fields.as_slice() else {
            break;
        };
        let (Ok(pid), Ok(vm)) = (pid.parse::<i32>(), vm.parse::<i32>()) else {
            break;
        };
        let player_pid = u32::try_from(pid).ok().and_then(NonZeroU32::new);
        return match *booted {
            "1" if let Some(player_pid) = player_pid => Ok(Status::Ready(player_pid)),
            "0" if pid <= 0 && vm <= 0 => Ok(Status::Stopped),
            // LDPlayer 14 reports 2 while Android boots.
            "0" | "1" | "2" => Ok(Status::Starting(player_pid)),
            _ => Err(EnvError::Manager(format!("invalid LDPlayer status: {row}"))),
        };
    }
    Err(EnvError::Manager(format!(
        "ldconsole list2 did not report a valid instance {index}"
    )))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn mumu_boot() -> Result<()> {
        assert_eq!(
            mumu_status(r#"{"error_code":0,"is_process_started":false}"#)?,
            Status::Stopped
        );
        assert_eq!(
            mumu_status(
                r#"{"error_code":0,"is_process_started":true,"is_android_started":false}"#,
            )?,
            Status::Starting(None)
        );
        let info = r#"{"error_code":0,"is_process_started":true,"is_android_started":true,"adb_port":16416}"#;
        assert_eq!(
            mumu_status(info)?,
            Status::Ready("127.0.0.1:16416".to_owned())
        );
        assert!(mumu_status(r#"{"error_code":1}"#).is_err());
        assert!(mumu_status("").is_err());
        Ok(())
    }

    #[test]
    fn ldplayer_14_booting() -> Result<()> {
        let row = "0,LDPlayer,460492,1246882,2,4072,24160,2560,1440,320";
        assert_eq!(ld_status(row, 0)?, Status::Starting(NonZeroU32::new(4072)));
        Ok(())
    }

    #[test]
    fn ld_instance_and_player_pid() -> Result<()> {
        let list = "0,stopped,0,0,0,-1,-1\r\n1,starting,12,13,0,45,67\r\n2,ready,15,16,1,87,98,1280,720,240";
        assert_eq!(ld_status(list, 0)?, Status::Stopped);
        assert!(matches!(ld_status(list, 1)?, Status::Starting(Some(_))));
        assert_eq!(
            ld_status(list, 2)?,
            Status::Ready(NonZeroU32::new(87).unwrap())
        );
        assert_eq!(ld_status("2,player,3,4,1,0,99", 2)?, Status::Starting(None));
        assert!(ld_status(list, 3).is_err());
        assert!(ld_status("0,truncated", 0).is_err());
        Ok(())
    }

    #[cfg(unix)]
    fn manager(dir: &std::path::Path) -> Programs {
        crate::env::process::tests::script(
            dir,
            r#"
                echo "$*" >> commands
                case "$0 $*" in
                    "manager info -v 1" | "manager list2") cat info ;;
                    "manager control -v 1 launch")
                        echo '{"error_code":0,"is_process_started":true,"is_android_started":true,"adb_port":16416}' > info
                        echo '{"errcode":0}' ;;
                    "manager control -v 1 shutdown")
                        echo '{"error_code":0,"is_process_started":false}' > info
                        echo '{"errcode":0}' ;;
                    "manager launch --index 1") echo '1,player,3,4,1,87,99' > info ;;
                    "manager quit --index 1") echo '1,player,0,0,0,-1,-1' > info ;;
                    "adb -s emulator-5556 shell getprop sys.boot_completed")
                        if test -f booted; then echo 1; else touch booted; echo 0; fi ;;
                    *) exit 1 ;;
                esac
            "#,
        )
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn boot_and_stop() -> Result<(), Box<dyn std::error::Error>> {
        use std::fs;

        use crate::{
            StopEnv,
            testing::{Program, execute, plan, spec, windows_device},
        };

        for (mumu, stopped, commands) in [
            (
                true,
                r#"{"error_code":0,"is_process_started":false}"#,
                "info -v 1\ncontrol -v 1 launch\ninfo -v 1\n\
                 info -v 1\ncontrol -v 1 shutdown\ninfo -v 1\n",
            ),
            (
                false,
                "1,player,0,0,0,-1,-1",
                "list2\nlaunch --index 1\n\
                 list2\n-s emulator-5556 shell getprop sys.boot_completed\n\
                 list2\n-s emulator-5556 shell getprop sys.boot_completed\n\
                 list2\nquit --index 1\nlist2\n",
            ),
        ] {
            let dir = tempfile::tempdir()?;
            fs::write(dir.path().join("info"), stopped)?;
            let program = Program::new();
            let mut spec = spec("");
            spec.device = windows_device(mumu, 1);
            let mut device = program.executor.open_with(spec, manager(dir.path()))?;
            let mut plan = plan(&[("", &["a"])]);
            plan.environment.start = true;
            plan.environment.stop = StopEnv::IfStarted;
            let status = execute(&mut device, plan).await;
            assert!(status.errors.is_empty(), "{:?}", status.errors);
            assert_eq!(fs::read_to_string(dir.path().join("commands"))?, commands);
            device.close().await;
        }
        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn instance_restarts() -> Result<(), Box<dyn std::error::Error>> {
        use std::fs;

        use crate::{
            DeviceKind, Error, StopEnv,
            testing::{Program, execute, plan, spec, windows_device},
        };

        let dir = tempfile::tempdir()?;
        let info = dir.path().join("info");
        let program = Program::new();
        let open = |device| {
            let mut spec = spec("");
            spec.device = device;
            program.executor.open_with(spec, manager(dir.path()))
        };

        let mumu = |port, booted| {
            format!(
                r#"{{"error_code":0,"is_process_started":true,"is_android_started":{booted},"adb_port":{port}}}"#
            )
        };
        let mut device = open(windows_device(true, 1))?;
        let commands = dir.path().join("commands");
        fs::write(&info, mumu(0, false))?;
        assert!(matches!(
            device.screenshot().await,
            Err(Error::Env(EnvError::Manager(_)))
        ));
        assert_eq!(fs::read_to_string(&commands)?, "info -v 1\n");
        fs::write(&info, mumu(16416, false))?;
        let mut stop = plan(&[]);
        stop.environment.stop = StopEnv::Always;
        device.screenshot().await?;
        fs::write(&info, mumu(16448, true))?;
        device.click(640, 360).await?;
        let calls = program.calls("mumu-1");
        assert!(calls.contains("extras MuMuEmulator12"));
        assert!(calls.contains("connect 127.0.0.1:16416"));
        assert!(calls.contains("connect 127.0.0.1:16448"));
        assert!(execute(&mut device, stop.clone()).await.errors.is_empty());
        assert!(execute(&mut device, stop).await.errors.is_empty());
        assert_eq!(
            fs::read_to_string(&commands)?
                .matches("control -v 1 shutdown")
                .count(),
            1
        );
        assert!(!device.is_connected());
        device.close().await;

        fs::write(&commands, "")?;
        fs::write(&info, "1,player,3,4,2,87,99")?;
        let mut device = open(windows_device(false, 1))?;
        let status = execute(&mut device, plan(&[("", &["a"])])).await;
        assert!(status.errors.is_empty());
        assert_eq!(fs::read_to_string(&commands)?, "list2\n");
        fs::write(&info, "1,player,3,4,1,88,99")?;
        device.screenshot().await?;
        let calls = program.calls("127.0.0.1_5557");
        assert!(calls.contains(r#""pid":87"#));
        assert!(calls.contains(r#""pid":88"#));
        assert_eq!(calls.matches("connect emulator-5556").count(), 2);
        assert_eq!(fs::read_to_string(&commands)?, "list2\nlist2\n");
        fs::write(&info, "1,player,3,4,2,0,99")?;
        assert!(matches!(
            device.click(640, 360).await,
            Err(Error::Env(EnvError::Manager(_)))
        ));
        assert!(!device.is_connected());
        assert_eq!(fs::read_to_string(&commands)?, "list2\nlist2\nlist2\n");
        fs::write(&info, "manager unavailable")?;
        assert!(matches!(device.click(640, 360).await, Err(Error::Env(_))));
        assert!(!device.is_connected());
        device.close().await;

        let mut plain = windows_device(false, 1);
        let DeviceKind::LdPlayer { controller, .. } = &mut plain else {
            unreachable!()
        };
        *controller = LdPlayerController::Adb {
            touch_mode: AdbTouchMode::default(),
        };
        let mut device = open(plain)?;
        program.take_calls("127.0.0.1_5557");
        for pid in [87, 88] {
            fs::write(&info, format!("1,player,3,4,1,{pid},99"))?;
            device.screenshot().await?;
            let calls = program.calls("127.0.0.1_5557");
            assert_eq!(calls.matches("connect emulator-5556").count(), 1);
            assert!(!calls.contains(r#""pid""#));
        }
        device.close().await;
        Ok(())
    }
}
