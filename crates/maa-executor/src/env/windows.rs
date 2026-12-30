use std::{num::NonZeroU32, time::Duration};

use maa_run_types::{
    AdbConnection, Connection, Controller, LdPlayerController, MuMuController, WindowsInstance,
};
use maa_types::ClientType;
use tokio::time::sleep;

use super::{
    DeviceBackend, EMULATOR_START_LIMIT, EnvError, QUERY_LIMIT, Result, STOP_LIMIT, Step, limited,
    process::{Programs, run},
};

const POLL: Duration = Duration::from_millis(500);

pub(super) struct Emulator {
    pub instance: WindowsInstance,
    pub controller: Kind,
    pub client_type: ClientType,
    pub programs: Programs,
}

pub(super) enum Kind {
    MuMu(MuMuController),
    LdPlayer(LdPlayerController),
}

#[derive(Debug, PartialEq)]
enum Status<T> {
    Stopped,
    Starting(Option<T>),
    Ready(T),
}

impl<T> Status<T> {
    fn map<U>(self, f: impl FnOnce(T) -> U) -> Status<U> {
        match self {
            Self::Stopped => Status::Stopped,
            Self::Starting(value) => Status::Starting(value.map(f)),
            Self::Ready(value) => Status::Ready(f(value)),
        }
    }
}

impl DeviceBackend for Emulator {
    fn connection(&self) -> Step<'_, Connection> {
        Box::pin(self.current_connection())
    }

    fn ensure_env<'a>(&'a self, allow_start: bool, started: &'a mut bool) -> Step<'a, Connection> {
        Box::pin(limited(
            EMULATOR_START_LIMIT,
            "the emulator to boot",
            self.ensure_running(allow_start, started),
        ))
    }

    fn stop_env(&self) -> Step<'_> {
        Box::pin(async {
            if self.query().await? == Status::Stopped {
                return Ok(());
            }
            limited(STOP_LIMIT, "the emulator to stop", self.stop()).await
        })
    }
}

impl Emulator {
    async fn current_connection(&self) -> Result<Connection> {
        match self.query().await? {
            Status::Ready(connection) | Status::Starting(Some(connection)) => Ok(connection),
            Status::Stopped => Err(EnvError::NotRunning(format!(
                "{} instance {}",
                self.instance.manager, self.instance.index
            ))),
            Status::Starting(None) => {
                let missing = if matches!(self.controller, Kind::MuMu(_)) {
                    "an ADB port"
                } else {
                    "a player PID"
                };
                Err(EnvError::Manager(format!(
                    "{} did not report {missing} for instance {}",
                    self.instance.manager, self.instance.index
                )))
            }
        }
    }

    async fn query(&self) -> Result<Status<Connection>> {
        limited(QUERY_LIMIT, "the emulator status", self.status()).await
    }

    fn endpoint(&self, address: String) -> AdbConnection {
        AdbConnection {
            adb_path: self.instance.adb_path.clone(),
            address,
            adb_lite: self.instance.adb_lite,
        }
    }

    async fn status(&self) -> Result<Status<Connection>> {
        let instance = &self.instance;
        let mut cmd = (self.programs)(&instance.manager);
        let index = instance.index;
        let status = match &self.controller {
            Kind::MuMu(controller) => {
                cmd.args(["info", "-v", &index.to_string()]);
                mumu_status(&run(cmd).await?)?.map(|address| {
                    let adb = self.endpoint(address);
                    match controller {
                        MuMuController::Adb { touch_mode } => {
                            super::adb(adb, "MuMuEmulator12", *touch_mode)
                        }
                        MuMuController::MuMu { touch_mode } => Controller::MuMu {
                            adb,
                            path: instance.path.clone(),
                            index,
                            touch_mode: *touch_mode,
                        },
                    }
                })
            }
            Kind::LdPlayer(controller) => {
                cmd.arg("list2");
                ld_status(&run(cmd).await?, index)?.map(|pid| {
                    let adb = self.endpoint(ldplayer_address(index));
                    match controller {
                        LdPlayerController::Adb { touch_mode } => {
                            super::adb(adb, "LDPlayer", *touch_mode)
                        }
                        LdPlayerController::LdPlayer { touch_mode } => Controller::LdPlayer {
                            adb,
                            path: instance.path.clone(),
                            index,
                            touch_mode: *touch_mode,
                            pid,
                        },
                    }
                })
            }
        };
        Ok(status.map(|controller| Connection {
            client_type: self.client_type,
            controller,
        }))
    }

    async fn control(&self, launch: bool) -> Result<()> {
        let mut cmd = (self.programs)(&self.instance.manager);
        let index = self.instance.index.to_string();
        if matches!(self.controller, Kind::MuMu(_)) {
            cmd.args([
                "control",
                "-v",
                &index,
                if launch { "launch" } else { "shutdown" },
            ]);
            let output = run(cmd).await?;
            if manager_json(&output)?["errcode"] != 0 {
                return Err(EnvError::Manager(output));
            }
        } else {
            cmd.args([if launch { "launch" } else { "quit" }, "--index", &index]);
            run(cmd).await?;
        }
        Ok(())
    }

    async fn has_booted(&self) -> Result<bool> {
        if matches!(self.controller, Kind::MuMu(_)) {
            return Ok(true);
        }
        let mut cmd = (self.programs)(&self.instance.adb_path);
        cmd.args([
            "-s",
            &ldplayer_address(self.instance.index),
            "shell",
            "getprop",
            "sys.boot_completed",
        ]);
        match run(cmd).await {
            Ok(boot) => Ok(boot.trim() == "1"),
            Err(EnvError::Failed { .. }) => Ok(false),
            Err(error) => Err(error),
        }
    }

    async fn ensure_running(&self, start: bool, started: &mut bool) -> Result<Connection> {
        let mut status = self.status().await?;
        if status == Status::Stopped {
            if !start {
                return Err(EnvError::NotRunning(format!(
                    "{} instance {}",
                    self.instance.manager, self.instance.index
                )));
            }
            self.control(true).await?;
            *started = true;
        }
        loop {
            if let Status::Ready(connection) = status
                && self.has_booted().await?
            {
                return Ok(connection);
            }
            sleep(POLL).await;
            status = self.status().await?;
        }
    }

    async fn stop(&self) -> Result<()> {
        self.control(false).await?;
        while self.status().await? != Status::Stopped {
            sleep(POLL).await;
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
    #[tokio::test]
    async fn instance_restarts() -> Result<(), Box<dyn std::error::Error>> {
        use std::fs;

        use maa_run_types::{AdbTouchMode, LdPlayerController};

        use crate::{
            DeviceKind, Error, StopEnv,
            env::process::tests::script,
            testing::{Program, execute, plan, spec, windows_device},
        };

        let dir = tempfile::tempdir()?;
        let info = dir.path().join("info");
        let program = Program::new();
        let open = |device| {
            let programs = script(
                dir.path(),
                r#"
                    case "$0 $*" in
                        "manager info -v 1" | "manager list2") echo query >> queries; cat info ;;
                        "manager control -v 1 shutdown")
                            echo shutdown >> actions
                            echo '{"error_code":0,"is_process_started":false}' > info
                            echo '{"errcode":0}' ;;
                        "adb -s emulator-5556 shell getprop sys.boot_completed") echo boot >> queries; echo 1 ;;
                        *) exit 1 ;;
                    esac
                "#,
            );
            let mut spec = spec("");
            spec.device = device;
            let backend = crate::env::with_programs(&spec, programs)?;
            program.executor.lock(spec, backend)
        };

        let mumu = |port, booted| {
            format!(
                r#"{{"error_code":0,"is_process_started":true,"is_android_started":{booted},"adb_port":{port}}}"#
            )
        };
        let mut device = open(windows_device(true, 1))?;
        let queries = dir.path().join("queries");
        fs::write(&info, mumu(0, false))?;
        assert!(matches!(
            device.screenshot().await,
            Err(Error::Env(EnvError::Manager(_)))
        ));
        assert_eq!(fs::read_to_string(&queries)?, "query\n");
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
            fs::read_to_string(dir.path().join("actions"))?,
            "shutdown\n"
        );
        assert!(!device.is_connected());
        device.close().await;

        fs::write(&queries, "")?;
        fs::write(&info, "1,player,3,4,2,87,99")?;
        let mut device = open(windows_device(false, 1))?;
        let status = execute(&mut device, plan(&[("", &["a"])])).await;
        assert!(status.errors.is_empty());
        assert_eq!(fs::read_to_string(&queries)?, "query\n");
        fs::write(&info, "1,player,3,4,1,88,99")?;
        device.screenshot().await?;
        let calls = program.calls("127.0.0.1_5557");
        assert!(calls.contains(r#""pid":87"#));
        assert!(calls.contains(r#""pid":88"#));
        assert_eq!(calls.matches("connect emulator-5556").count(), 2);
        assert_eq!(fs::read_to_string(&queries)?, "query\nquery\n");
        fs::write(&info, "1,player,3,4,2,0,99")?;
        assert!(matches!(
            device.click(640, 360).await,
            Err(Error::Env(EnvError::Manager(_)))
        ));
        assert!(!device.is_connected());
        assert_eq!(fs::read_to_string(&queries)?, "query\nquery\nquery\n");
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
