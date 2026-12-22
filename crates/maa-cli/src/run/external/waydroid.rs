use std::{
    io::{Read, Seek},
    net::Ipv4Addr,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use log::info;
use maa_types::ClientType as AndroidClient;

use crate::config::task::ClientType;

#[cfg_attr(test, derive(PartialEq, Debug))]
pub struct WaydroidApp {
    package: &'static str,
}

impl WaydroidApp {
    pub const fn new(client: ClientType) -> Self {
        let android = match client {
            ClientType::Official => AndroidClient::Official,
            ClientType::Bilibili => AndroidClient::Bilibili,
            ClientType::Txwy => AndroidClient::Txwy,
            ClientType::YoStarEN => AndroidClient::YoStarEN,
            ClientType::YoStarJP => AndroidClient::YoStarJP,
            ClientType::YoStarKR => AndroidClient::YoStarKR,
        };
        Self {
            package: android.to_package(),
        }
    }
}

enum Status {
    Stopped,
    Frozen,
    Starting,
    Running(Ipv4Addr),
}

fn parse_status(output: &str) -> Result<Status> {
    let field = |name| {
        output
            .lines()
            .find_map(|line| line.strip_prefix(name).map(str::trim))
    };
    match field("Session:") {
        Some("STOPPED") => return Ok(Status::Stopped),
        Some("RUNNING") => {}
        _ => bail!("Unexpected Waydroid session status: {output}"),
    }
    match field("Container:") {
        Some("FROZEN") => return Ok(Status::Frozen),
        Some("RUNNING") => {}
        _ => return Ok(Status::Starting),
    }
    let ip = match field("IP address:") {
        None | Some("" | "UNKNOWN") => return Ok(Status::Starting),
        Some(ip) => ip,
    };
    let address = ip
        .parse::<Ipv4Addr>()
        .with_context(|| format!("Invalid Waydroid IP address: {ip}"))?;
    ensure!(
        !address.is_unspecified()
            && !address.is_broadcast()
            && !address.is_multicast()
            && !address.is_loopback(),
        "Invalid Waydroid IP address: {ip}"
    );
    Ok(Status::Running(address))
}

fn query(command: &mut Command, deadline: Instant) -> Result<Option<String>> {
    let now = Instant::now();
    if now >= deadline {
        return Ok(None);
    }
    let limit = deadline.min(now + Duration::from_secs(3));
    // A pipe could fill before exit or stay open in a descendant.
    let mut stdout = tempfile::tempfile()?;
    command.stdin(Stdio::null()).stdout(stdout.try_clone()?);
    let mut child = command
        .spawn()
        .with_context(|| format!("Failed to run {command:?}"))?;
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "{command:?} exited with {status}");
            stdout.rewind()?;
            let mut output = String::new();
            stdout.read_to_string(&mut output)?;
            return Ok(Some(output));
        }
        let remaining = limit.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            child
                .kill()
                .with_context(|| format!("Failed to stop {command:?}"))?;
            child
                .wait()
                .with_context(|| format!("Failed to reap {command:?}"))?;
            return Ok(None);
        }
        thread::sleep(remaining.min(Duration::from_millis(20)));
    }
}

fn check_launch(launch: &mut Option<Child>) -> Result<()> {
    if let Some(child) = launch
        && let Some(status) = child.try_wait()?
    {
        ensure!(
            status.success(),
            "`waydroid app launch` exited with {status}"
        );
    }
    Ok(())
}

fn wait_for_waydroid(
    waydroid: impl Fn() -> Command,
    package: Option<&str>,
    deadline: Instant,
) -> Result<String> {
    let mut launch = None;
    let mut waiting_for = "session status";
    while Instant::now() < deadline {
        check_launch(&mut launch)?;
        let output = query(waydroid().arg("status"), deadline)?;
        check_launch(&mut launch)?;
        let status = output.as_deref().map(parse_status).transpose()?;
        waiting_for = match (status, package) {
            (None, _) => "session status",
            (Some(Status::Stopped), None) => bail!("Waydroid session is stopped"),
            (Some(Status::Frozen), None) => bail!("Waydroid container is frozen"),
            (Some(Status::Stopped | Status::Frozen), Some(package)) => {
                if launch.is_none() {
                    ensure!(
                        Instant::now() < deadline,
                        "Timed out checking Waydroid status"
                    );
                    info!("Launching {package} in Waydroid");
                    // On a cold start the launcher owns the session and stays alive.
                    launch = Some(
                        waydroid()
                            .args(["app", "launch", package])
                            .stdin(Stdio::null())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .spawn()
                            .context("Failed to spawn `waydroid app launch`")?,
                    );
                }
                "app launch"
            }
            (Some(Status::Starting), _) => "running container with an IP address",
            (Some(Status::Running(_)), _) => {
                let boot = query(
                    waydroid().args(["prop", "get", "sys.boot_completed"]),
                    deadline,
                )?;
                // Before boot completes, status may still show the previous DHCP lease.
                if boot.as_deref().map(str::trim) == Some("1")
                    && let Some(status) = query(waydroid().arg("status"), deadline)?
                    && let Status::Running(ip) = parse_status(&status)?
                    && Instant::now() < deadline
                {
                    check_launch(&mut launch)?;
                    return Ok(format!("{ip}:5555"));
                }
                "sys.boot_completed=1"
            }
        };
        thread::sleep(
            deadline
                .saturating_duration_since(Instant::now())
                .min(Duration::from_millis(500)),
        );
    }
    check_launch(&mut launch)?;
    bail!("Timed out waiting for Waydroid {waiting_for}")
}

impl super::ExternalApp for WaydroidApp {
    fn open(&self, start_if_needed: bool) -> Result<Option<String>> {
        let deadline = Instant::now() + Duration::from_secs(60);
        wait_for_waydroid(
            || Command::new("waydroid"),
            start_if_needed.then_some(self.package),
            deadline,
        )
        .map(Some)
    }

    fn close(&self) -> Result<()> {
        info!("Stopping Waydroid session");
        let status = std::process::Command::new("waydroid")
            .args(["session", "stop"])
            .status()
            .context("Failed to run `waydroid session stop`")?;
        if !status.success() {
            bail!("`waydroid session stop` exited with {status}");
        }
        Ok(())
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{fs, path::Path};

    use super::*;

    #[test]
    fn status() -> Result<()> {
        assert!(matches!(
            parse_status("Session:\tSTOPPED")?,
            Status::Stopped
        ));
        assert!(parse_status("Session: NOT RUNNING").is_err());
        let running = "Session: RUNNING\nContainer: RUNNING\nIP address: ";
        for ip in ["", "UNKNOWN"] {
            assert!(matches!(
                parse_status(&format!("{running}{ip}"))?,
                Status::Starting
            ));
        }
        for ip in ["invalid", "192.168.240.112:5555", "0.0.0.0", "127.0.0.1"] {
            assert!(parse_status(&format!("{running}{ip}")).is_err());
        }
        let frozen = "Session: RUNNING\nContainer: FROZEN\nIP address: 192.168.240.112";
        assert!(matches!(parse_status(frozen)?, Status::Frozen));
        Ok(())
    }

    fn script(dir: &Path, body: &'static str) -> impl Fn() -> Command + Copy {
        move || {
            let mut command = Command::new("sh");
            command.current_dir(dir).args(["-ec", body, "waydroid"]);
            command
        }
    }

    #[test]
    fn cold_start_without_adb_log() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let waydroid = script(
            dir.path(),
            r#"
case "$*" in
    status)
        if test -f "$0.started"; then
            ip=192.168.240.100
            if test -f "$0.ready"; then ip=192.168.240.112; fi
            printf 'Session: RUNNING\nContainer: RUNNING\nIP address: %s\n' "$ip"
        else
            echo 'Session: STOPPED'
        fi ;;
    "app launch com.hypergryph.arknights") touch "$0.started" ;;
    "prop get sys.boot_completed")
        if test -f "$0.boot"; then touch "$0.ready"; echo 1; else touch "$0.boot"; fi ;;
    *) exit 2 ;;
esac"#,
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        let error = wait_for_waydroid(waydroid, None, deadline).unwrap_err();
        assert_eq!(error.to_string(), "Waydroid session is stopped");
        assert!(!dir.path().join("waydroid.started").exists());
        let app = WaydroidApp::new(ClientType::Official);
        assert_eq!(
            wait_for_waydroid(waydroid, Some(app.package), deadline)?,
            "192.168.240.112:5555"
        );
        Ok(())
    }

    #[test]
    fn frozen_launches_requested_client_once() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let waydroid = script(
            dir.path(),
            r#"
case "$*" in
    status)
        echo 'Session: RUNNING'
        if test -f ready; then
            printf 'Container: RUNNING\nIP address: 192.168.240.112\n'
        else
            echo 'Container: FROZEN'
            if test -f launched; then touch ready; fi
        fi ;;
    "app launch tw.txwy.and.arknights") echo launch >> launched ;;
    "prop get sys.boot_completed") echo 1 ;;
    *) exit 2 ;;
esac"#,
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        let error = wait_for_waydroid(waydroid, None, deadline).unwrap_err();
        assert_eq!(error.to_string(), "Waydroid container is frozen");
        assert!(!dir.path().join("launched").exists());
        let app = WaydroidApp::new(ClientType::Txwy);
        assert_eq!(
            wait_for_waydroid(waydroid, Some(app.package), deadline)?,
            "192.168.240.112:5555"
        );
        assert_eq!(fs::read_to_string(dir.path().join("launched"))?, "launch\n");
        Ok(())
    }

    #[test]
    fn running_skips_launch() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let waydroid = script(
            dir.path(),
            r#"
case "$*" in
    status) printf 'Session: RUNNING\nContainer: RUNNING\nIP address: 192.168.240.112\n' ;;
    "prop get sys.boot_completed") echo 1 ;;
    *) exit 2 ;;
esac"#,
        );
        let app = WaydroidApp::new(ClientType::Bilibili);
        for package in [None, Some(app.package)] {
            let deadline = Instant::now() + Duration::from_secs(5);
            assert_eq!(
                wait_for_waydroid(waydroid, package, deadline)?,
                "192.168.240.112:5555"
            );
        }
        Ok(())
    }

    #[test]
    fn startup_failure() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let waydroid = script(
            dir.path(),
            r#"
if test "$1" = status; then echo 'Session: STOPPED'; else exit 7; fi"#,
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        let app = WaydroidApp::new(ClientType::Official);
        let error = wait_for_waydroid(waydroid, Some(app.package), deadline).unwrap_err();
        assert!(
            error.to_string().contains("app launch` exited"),
            "{error:#}"
        );
        Ok(())
    }

    #[test]
    fn startup_deadline_reaps_stalled_query() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let waydroid = script(
            dir.path(),
            r#"
if test "$1" = status; then
    printf 'Session: RUNNING\nContainer: RUNNING\nIP address: 192.168.240.112\n'
else
    echo $$ > "$0.pid"
    exec sleep 10
fi"#,
        );
        let deadline = Instant::now() + Duration::from_millis(500);
        let error = wait_for_waydroid(waydroid, None, deadline).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("Timed out waiting for Waydroid sys.boot_completed"),
            "{error:#}"
        );
        assert!(Instant::now() >= deadline && deadline.elapsed() < Duration::from_secs(2));
        let pid = fs::read_to_string(dir.path().join("waydroid.pid"))?;
        let pid = pid.trim();
        assert!(!Path::new(&format!("/proc/{pid}")).exists());
        Ok(())
    }
}
