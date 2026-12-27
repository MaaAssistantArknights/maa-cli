use std::time::Duration;

use tokio::time::sleep;

use super::{
    EnvError, Result,
    process::{Programs, run},
};

const POLL: Duration = Duration::from_millis(500);

pub(crate) struct Emulator {
    pub manager: String,
    pub adb: String,
    pub index: u16,
    pub mumu: bool,
    pub address: String,
    pub programs: Programs,
}

#[derive(Debug, PartialEq)]
enum Status {
    Stopped,
    Starting,
    Ready { address: String, pid: Option<u32> },
}

impl Emulator {
    async fn status(&self) -> Result<Status> {
        let mut cmd = (self.programs)(&self.manager);
        if self.mumu {
            cmd.args(["info", "-v", &self.index.to_string()]);
            mumu_status(&run(cmd).await?, &self.address)
        } else {
            cmd.arg("list2");
            ld_status(&run(cmd).await?, self.index, &self.address)
        }
    }

    async fn control(&self, launch: bool) -> Result<()> {
        let mut cmd = (self.programs)(&self.manager);
        let index = self.index.to_string();
        if self.mumu {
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

    pub(super) async fn is_running(&self) -> Result<bool> {
        Ok(self.status().await? != Status::Stopped)
    }

    async fn has_booted(&self, address: &str) -> Result<bool> {
        if self.mumu || !address.starts_with("emulator-") {
            return Ok(true);
        }
        let mut cmd = (self.programs)(&self.adb);
        cmd.args(["-s", address, "shell", "getprop", "sys.boot_completed"]);
        match run(cmd).await {
            Ok(boot) => Ok(boot.trim() == "1"),
            Err(EnvError::Failed { .. }) => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub(super) async fn ensure_running(
        &self,
        start: bool,
        started: &mut bool,
    ) -> Result<(String, Option<u32>)> {
        let mut status = self.status().await?;
        if status == Status::Stopped {
            if !start {
                return Err(EnvError::NotRunning(format!(
                    "{} instance {}",
                    self.manager, self.index
                )));
            }
            self.control(true).await?;
            *started = true;
        }
        loop {
            if let Status::Ready { address, pid } = status
                && self.has_booted(&address).await?
            {
                return Ok((address, pid));
            }
            sleep(POLL).await;
            status = self.status().await?;
        }
    }

    pub(super) async fn stop(&self) -> Result<()> {
        if self.is_running().await? {
            self.control(false).await?;
            while self.is_running().await? {
                sleep(POLL).await;
            }
        }
        Ok(())
    }
}

fn manager_json(output: &str) -> Result<serde_json::Value> {
    serde_json::from_str(output)
        .map_err(|e| EnvError::Manager(format!("invalid MuMuManager response: {e}")))
}

fn mumu_status(output: &str, address: &str) -> Result<Status> {
    let info = manager_json(output)?;
    if info["error_code"] != 0 {
        return Err(EnvError::Manager(output.to_owned()));
    }
    match (
        info["is_process_started"].as_bool(),
        info["is_android_started"].as_bool(),
    ) {
        (Some(false), _) => Ok(Status::Stopped),
        (Some(true), Some(false)) => Ok(Status::Starting),
        (Some(true), Some(true)) => {
            let address = if address.is_empty() {
                let port = info["adb_port"]
                    .as_u64()
                    .filter(|p| (1..=65535).contains(p))
                    .ok_or_else(|| {
                        EnvError::Manager("MuMu did not report an ADB port".to_owned())
                    })?;
                let host = info["adb_host_ip"].as_str().unwrap_or("127.0.0.1");
                format!("{host}:{port}")
            } else {
                address.to_owned()
            };
            Ok(Status::Ready { address, pid: None })
        }
        _ => Err(EnvError::Manager(output.to_owned())),
    }
}

fn ld_status(output: &str, index: u16, address: &str) -> Result<Status> {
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
        return match *booted {
            "1" if pid > 0 => Ok(Status::Ready {
                address: address.to_owned(),
                pid: Some(pid as u32),
            }),
            "0" if pid <= 0 && vm <= 0 => Ok(Status::Stopped),
            // LDPlayer 14 reports 2 while Android boots.
            "0" | "1" | "2" => Ok(Status::Starting),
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
            mumu_status(r#"{"error_code":0,"is_process_started":false}"#, "")?,
            Status::Stopped
        );
        assert_eq!(
            mumu_status(
                r#"{"error_code":0,"is_process_started":true,"is_android_started":false}"#,
                ""
            )?,
            Status::Starting
        );
        let info = r#"{"error_code":0,"is_process_started":true,"is_android_started":true,"adb_port":16416}"#;
        for (address, expected) in [("", "127.0.0.1:16416"), ("custom", "custom")] {
            assert_eq!(mumu_status(info, address)?, Status::Ready {
                address: expected.to_owned(),
                pid: None
            });
        }
        assert!(mumu_status(r#"{"error_code":1}"#, "").is_err());
        assert!(mumu_status("", "").is_err());
        Ok(())
    }

    #[test]
    fn ldplayer_14_booting() -> Result<()> {
        let row = "0,LDPlayer,460492,1246882,2,4072,24160,2560,1440,320";
        assert_eq!(ld_status(row, 0, "emulator-5554")?, Status::Starting);
        Ok(())
    }

    #[test]
    fn ld_instance_and_player_pid() -> Result<()> {
        let list = "0,stopped,0,0,0,-1,-1\r\n1,starting,12,13,0,45,67\r\n2,ready,15,16,1,87,98,1280,720,240";
        assert_eq!(ld_status(list, 0, "")?, Status::Stopped);
        assert_eq!(ld_status(list, 1, "")?, Status::Starting);
        assert_eq!(ld_status(list, 2, "emulator-5558")?, Status::Ready {
            address: "emulator-5558".to_owned(),
            pid: Some(87)
        });
        assert!(ld_status(list, 3, "").is_err());
        assert!(ld_status("0,truncated", 0, "").is_err());
        Ok(())
    }
}
