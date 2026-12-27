use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use tokio::time::sleep;

use super::{
    EnvError, Result,
    process::{self, Process, Programs, run},
};

const POLL: Duration = Duration::from_millis(750);

// Pass profile values as data. Never close an arbitrary HD-Player process.
const PLAYER: &str = r#"
$ErrorActionPreference = 'Stop'
$all = @(Get-CimInstance Win32_Process -Filter "Name='HD-Player.exe'")
$players = @($all | Where-Object {
    $_.ExecutablePath -eq $env:MAA_BS_PLAYER -and
    $_.CommandLine -match '(?:^|\s)"?--instance"?(?:\s+|=)"?([a-zA-Z0-9_-]+)"?(?:\s|$)' -and
    $Matches[1] -ceq $env:MAA_BS_INSTANCE
})
if (!$players.Count -and $all.Count -and $env:MAA_BS_PORT) {
    $owners = @(Get-NetTCPConnection -State Listen -LocalAddress 127.0.0.1 -LocalPort $env:MAA_BS_PORT -ErrorAction SilentlyContinue |
        Select-Object -ExpandProperty OwningProcess)
    $players = @($all | Where-Object {
        $owners -contains $_.ProcessId -and
        (!$_.ExecutablePath -or $_.ExecutablePath -eq $env:MAA_BS_PLAYER) -and
        $_.CommandLine -notmatch '--instance'
    })
}
if ($players.Count -gt 1) { throw 'Ambiguous BlueStacks instance' }
if (!$players.Count) { 'stopped'; exit 0 }
if ($env:MAA_BS_CLOSE -eq '1') {
    $player = Get-Process -Id $players[0].ProcessId
    if ($player.ProcessName -ne 'HD-Player' -or ($player.Path -and $player.Path -ne $env:MAA_BS_PLAYER) -or !$player.CloseMainWindow()) {
        'close-denied'
        exit 0
    }
}
'running'
"#;

pub(crate) struct BlueStacks {
    programs: Programs,
    player: String,
    config: PathBuf,
    instance: String,
    adb: String,
    address: String,
}

impl BlueStacks {
    pub(super) fn new(
        connection: &maa_worker::Connection,
        player: &str,
        config: &Path,
        instance: &str,
    ) -> Result<Self> {
        if !Path::new(player).is_absolute() || !config.is_absolute() {
            return Err(EnvError::BlueStacks(
                "player and configuration paths must be absolute".into(),
            ));
        }
        if instance.is_empty()
            || !instance
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err(EnvError::BlueStacks("invalid instance ID".into()));
        }
        Ok(Self {
            programs: process::system(),
            player: player.to_owned(),
            config: config.to_owned(),
            instance: instance.to_owned(),
            adb: connection.adb_path.clone(),
            address: connection.address.clone(),
        })
    }

    async fn player(&self, close: bool) -> Result<bool> {
        // Elevated players can hide both the executable path and the command line.
        let port = self
            .port()?
            .map(|port| port.to_string())
            .unwrap_or_default();
        let mut cmd = (self.programs)("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", PLAYER])
            .env("MAA_BS_PORT", port)
            .env("MAA_BS_PLAYER", &self.player)
            .env("MAA_BS_INSTANCE", &self.instance)
            .env("MAA_BS_CLOSE", if close { "1" } else { "0" });
        match run(cmd).await?.trim() {
            "running" => Ok(true),
            "stopped" => Ok(false),
            "close-denied" => Err(EnvError::BlueStacks(format!(
                "cannot close {} normally. Close it manually and check whether BlueStacks runs as administrator",
                self.instance
            ))),
            _ => Err(EnvError::BlueStacks("unexpected player status".into())),
        }
    }

    pub(super) async fn is_running(&self) -> Result<bool> {
        self.player(false).await
    }

    pub(super) async fn stop(&self) -> Result<()> {
        if self.player(true).await? {
            while self.is_running().await? {
                sleep(POLL).await;
            }
        }
        Ok(())
    }

    fn read_config(&self) -> Result<String> {
        fs::read_to_string(&self.config)
            .map_err(|e| EnvError::BlueStacks(format!("{}: {e}", self.config.display())))
    }

    fn port(&self) -> Result<Option<u16>> {
        adb_port(&self.read_config()?, &self.instance)
    }

    fn address(&self) -> Result<Option<String>> {
        let conf = self.read_config()?;
        if conf
            .lines()
            .any(|line| line.trim() == r#"bst.enable_adb_access="0""#)
        {
            return Err(EnvError::BlueStacks(
                "enable Android Debug Bridge in Settings > Advanced and save changes".into(),
            ));
        }
        let port = adb_port(&conf, &self.instance)?;
        Ok(if self.address.is_empty() {
            port.map(|port| format!("127.0.0.1:{port}"))
        } else {
            Some(self.address.clone())
        })
    }

    async fn booted(&self, address: &str) -> Result<bool> {
        if address.contains(':') {
            let mut connect = (self.programs)(&self.adb);
            connect.args(["connect", address]);
            match run(connect).await {
                Ok(_) => {}
                Err(EnvError::Failed { .. }) => return Ok(false),
                Err(e) => return Err(e),
            }
        }
        let mut cmd = (self.programs)(&self.adb);
        cmd.args(["-s", address, "shell", "getprop", "sys.boot_completed"]);
        match run(cmd).await {
            Ok(value) => Ok(value.trim() == "1"),
            Err(EnvError::Failed { .. }) => Ok(false),
            Err(e) => Err(e),
        }
    }

    pub(super) async fn ensure_running(&self, start: bool, started: &mut bool) -> Result<String> {
        self.address()?;
        let mut child = None;
        if !self.is_running().await? {
            if !start {
                return Err(EnvError::NotRunning(format!(
                    "BlueStacks {}",
                    self.instance
                )));
            }
            let mut cmd = (self.programs)(&self.player);
            cmd.args(["--instance", &self.instance]);
            child = Some(Process::spawn(cmd)?);
            *started = true;
        }
        loop {
            if let Some(address) = self.address()?
                && self.booted(&address).await?
                && self.is_running().await?
                && self.address()?.as_ref() == Some(&address)
            {
                return Ok(address);
            }
            if let Some(process) = &mut child
                && let Some(status) = process.exit_status()?
                && let Some(process) = child.take()
                && !status.success()
            {
                *started = false;
                return Err(process.failed(status));
            }
            sleep(POLL).await;
        }
    }
}

fn adb_port(conf: &str, instance: &str) -> Result<Option<u16>> {
    let prefix = format!("bst.instance.{instance}.");
    let mut found = false;
    let mut configured = None;
    let mut current = None;
    for line in conf.trim_start_matches('\u{feff}').lines() {
        let Some((key, value)) = line
            .trim()
            .strip_prefix(&prefix)
            .and_then(|s| s.split_once('='))
        else {
            continue;
        };
        found = true;
        let port = || {
            value
                .trim()
                .trim_matches('"')
                .parse::<u16>()
                .ok()
                .filter(|p| *p != 0)
        };
        match key.trim() {
            "status.adb_port" => current = Some(port()),
            "adb_port" => configured = port(),
            _ => {}
        }
    }
    if !found {
        return Err(EnvError::BlueStacks(format!(
            "instance {instance} not found in bluestacks.conf"
        )));
    }
    Ok(current.unwrap_or(configured))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn reread_port_on_reconnect() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let config = dir.path().join("bluestacks.conf");
        let mut device = BlueStacks {
            programs: process::system(),
            player: String::new(),
            config: config.clone(),
            instance: "Pie64".to_owned(),
            adb: String::new(),
            address: String::new(),
        };
        for port in [5555, 6167] {
            fs::write(
                &config,
                format!("bst.instance.Pie64.status.adb_port={port}"),
            )?;
            assert_eq!(device.address()?, Some(format!("127.0.0.1:{port}")));
        }
        device.address = "127.0.0.1:6000".to_owned();
        assert_eq!(device.address()?.as_deref(), Some("127.0.0.1:6000"));
        fs::write(
            &config,
            "bst.enable_adb_access=\"0\"\nbst.instance.Pie64.adb_port=5555",
        )?;
        assert!(matches!(device.address(), Err(EnvError::BlueStacks(_))));
        assert_eq!(device.port()?, Some(5555));
        Ok(())
    }

    #[test]
    fn exact_instance_and_live_port() -> Result<()> {
        let conf = "\u{feff}bst.instance.Pie64_2.adb_port=\"5565\"\r\nbst.instance.Pie64.status.adb_port=\"5555\"\r\nbst.instance.Pie64_2.status.adb_port=\"6001\"";
        assert_eq!(adb_port(conf, "Pie64")?, Some(5555));
        assert_eq!(adb_port(conf, "Pie64_2")?, Some(6001));
        assert!(adb_port(conf, "Pie6").is_err());
        Ok(())
    }

    #[test]
    fn wait_for_a_valid_dynamic_port() -> Result<()> {
        let conf = "bst.instance.Rvc64.adb_port=\"5555\"";
        assert_eq!(adb_port(conf, "Rvc64")?, Some(5555));
        for port in ["0", "-1", "", "65536", "invalid"] {
            let updating = format!("{conf}\nbst.instance.Rvc64.status.adb_port=\"{port}\"");
            assert_eq!(adb_port(&updating, "Rvc64")?, None);
        }
        Ok(())
    }
}
