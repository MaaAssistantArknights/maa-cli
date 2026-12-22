use std::{
    io::{Read, Seek},
    net::Ipv4Addr,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use log::info;

#[cfg_attr(test, derive(PartialEq, Debug))]
pub struct WaydroidApp<'a> {
    adb_path: &'a str,
}

impl<'a> WaydroidApp<'a> {
    pub const fn new(adb_path: &'a str) -> Self {
        Self { adb_path }
    }

    fn prepare_adb(
        &self,
        command: impl Fn(&str) -> Command,
        address: &str,
        deadline: Instant,
    ) -> Result<()> {
        let adb = || command(self.adb_path);
        let offline = || -> Result<bool> {
            let devices =
                query(adb().arg("devices"), deadline)?.context("Timed out listing ADB devices")?;
            let state = devices.lines().find_map(|line| {
                let mut fields = line.split_whitespace();
                (fields.next()? == address).then_some(fields.next()?)
            });
            ensure!(
                state != Some("unauthorized"),
                "Authorize ADB debugging in Waydroid for {address}"
            );
            Ok(state == Some("offline"))
        };

        if offline()? {
            info!("Disconnecting offline Waydroid device {address}");
            let result = query(adb().args(["disconnect", address]), deadline);
            ensure!(
                Instant::now() < deadline,
                "Timed out disconnecting {address}"
            );
            // The transport may have disappeared or recovered before disconnect ran.
            if offline()? {
                result?.context("Timed out disconnecting offline Waydroid device")?;
                bail!("Waydroid device {address} is still offline after ADB disconnect");
            }
        }
        Ok(())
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

fn check_session(session: &mut Option<Child>) -> Result<()> {
    if let Some(child) = session
        && let Some(status) = child.try_wait()?
    {
        ensure!(
            status.success(),
            "`waydroid session start` exited with {status}"
        );
    }
    Ok(())
}

fn wait_for_waydroid(
    command: impl Fn(&str) -> Command,
    start_if_needed: bool,
    deadline: Instant,
) -> Result<String> {
    let waydroid = || command("waydroid");
    let mut session = None;
    let mut waiting_for = "session status";
    while Instant::now() < deadline {
        check_session(&mut session)?;
        let output = query(waydroid().arg("status"), deadline)?;
        check_session(&mut session)?;
        waiting_for = match output.as_deref().map(parse_status).transpose()? {
            None => "session status",
            Some(Status::Stopped) => {
                ensure!(start_if_needed, "Waydroid session is stopped");
                if session.is_none() {
                    ensure!(
                        Instant::now() < deadline,
                        "Timed out checking Waydroid status"
                    );
                    info!("Starting Waydroid session");
                    session = Some(
                        waydroid()
                            .args(["session", "start"])
                            .stdin(Stdio::null())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .spawn()
                            .context("Failed to spawn `waydroid session start`")?,
                    );
                }
                "session start"
            }
            Some(Status::Frozen) => {
                query(
                    command("dbus-send").args([
                        "--system",
                        "--print-reply",
                        "--dest=id.waydro.Container",
                        "/ContainerManager",
                        "id.waydro.ContainerManager.Unfreeze",
                    ]),
                    deadline,
                )
                .context("Failed to unfreeze Waydroid")?;
                "container to unfreeze"
            }
            Some(Status::Starting) => "running container with an IP address",
            Some(Status::Running(_)) => {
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
                    check_session(&mut session)?;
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
    check_session(&mut session)?;
    bail!("Timed out waiting for Waydroid {waiting_for}")
}

impl super::ExternalApp for WaydroidApp<'_> {
    fn open(&self, start_if_needed: bool) -> Result<Option<String>> {
        let deadline = Instant::now() + Duration::from_secs(60);
        let command = |name: &str| Command::new(name);
        let address = wait_for_waydroid(command, start_if_needed, deadline)?;
        self.prepare_adb(command, &address, deadline)?;
        ensure!(
            Instant::now() < deadline,
            "Timed out preparing Waydroid ADB"
        );
        Ok(Some(address))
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

    fn script(dir: &Path, body: &'static str) -> impl Fn(&str) -> Command + Copy {
        move |name| {
            let mut command = Command::new("sh");
            command.current_dir(dir).args(["-ec", body, name]);
            command
        }
    }

    #[test]
    fn disconnect_only_offline_target() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let command = script(
            dir.path(),
            r#"
test "$0" = "/custom path/adb"
case "$*" in
    devices)
        printf 'List of devices attached\n192.168.240.112:55550\toffline\n'
        if test -s state; then printf '192.168.240.112:5555\t%s\r\n' "$(cat state)"; fi ;;
    "disconnect 192.168.240.112:5555") echo "$*" >> calls; : > state ;;
    *) exit 2 ;;
esac"#,
        );
        let app = WaydroidApp::new("/custom path/adb");
        let prepare = || {
            app.prepare_adb(
                command,
                "192.168.240.112:5555",
                Instant::now() + Duration::from_secs(2),
            )
        };
        let state = dir.path().join("state");
        for value in ["", "device", "offline-other"] {
            fs::write(&state, value)?;
            prepare()?;
        }
        fs::write(&state, "unauthorized")?;
        assert!(prepare().unwrap_err().to_string().contains("Authorize"));
        let calls = dir.path().join("calls");
        assert!(!calls.exists());
        fs::write(&state, "offline")?;
        prepare()?;
        assert_eq!(
            fs::read_to_string(calls)?,
            "disconnect 192.168.240.112:5555\n"
        );
        Ok(())
    }

    #[test]
    fn adb_failure_and_race() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let app = WaydroidApp::new("adb");
        let prepare = |body, timeout| {
            app.prepare_adb(script(dir.path(), body), "target", Instant::now() + timeout)
        };
        let limit = Duration::from_secs(2);
        assert!(prepare("exit 7", limit).is_err());
        assert!(prepare("echo target offline", limit).is_err());
        let failed = r#"if test "$1" = devices; then echo target offline; else exit 7; fi"#;
        assert!(
            prepare(failed, limit)
                .unwrap_err()
                .to_string()
                .contains("exit status: 7")
        );
        prepare(
            r#"
if test "$1" = disconnect; then touch gone; exit 1; fi
if ! test -f gone; then echo target offline; fi"#,
            limit,
        )?;
        let short = Duration::from_millis(300);
        let error = prepare("exec sleep 10", short).unwrap_err();
        assert!(error.to_string().contains("Timed out listing ADB devices"));
        let stalled = r#"if test "$1" = devices; then echo target offline; else exec sleep 10; fi"#;
        let error = prepare(stalled, short).unwrap_err();
        assert!(error.to_string().contains("Timed out disconnecting"));
        Ok(())
    }

    #[test]
    fn cold_start_without_adb_log() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let waydroid = script(
            dir.path(),
            r#"
case "$*" in
    status)
        if test -f "$0.visible"; then
            ip=192.168.240.100
            if test -f "$0.ready"; then ip=192.168.240.112; fi
            printf 'Session: RUNNING\nContainer: RUNNING\nIP address: %s\n' "$ip"
        else
            echo 'Session: STOPPED'
            if test -f "$0.started"; then touch "$0.visible"; fi
        fi ;;
    "session start") echo start >> "$0.started" ;;
    "prop get sys.boot_completed")
        if test -f "$0.boot"; then touch "$0.ready"; echo 1; else touch "$0.boot"; fi ;;
    *) exit 2 ;;
esac"#,
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        let error = wait_for_waydroid(waydroid, false, deadline).unwrap_err();
        assert_eq!(error.to_string(), "Waydroid session is stopped");
        assert!(!dir.path().join("waydroid.started").exists());
        assert_eq!(
            wait_for_waydroid(waydroid, true, deadline)?,
            "192.168.240.112:5555"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("waydroid.started"))?,
            "start\n"
        );
        Ok(())
    }

    #[test]
    fn frozen_resumes_without_starting_game() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let command = script(
            dir.path(),
            r#"
case "$0 $*" in
    "waydroid status")
        echo 'Session: RUNNING'
        if test -f resumed; then
            printf 'Container: RUNNING\nIP address: 192.168.240.112\n'
        else
            printf 'Container: FROZEN\nIP address: 192.168.240.100\n'
        fi ;;
    "dbus-send --system --print-reply --dest=id.waydro.Container /ContainerManager id.waydro.ContainerManager.Unfreeze")
        touch resumed ;;
    "waydroid prop get sys.boot_completed") test -f resumed && echo 1 ;;
    *) exit 2 ;;
esac"#,
        );
        for start_if_needed in [false, true] {
            let deadline = Instant::now() + Duration::from_secs(5);
            assert_eq!(
                wait_for_waydroid(command, start_if_needed, deadline)?,
                "192.168.240.112:5555"
            );
            fs::remove_file(dir.path().join("resumed"))?;
        }
        Ok(())
    }

    #[test]
    fn unfreeze_failure() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let command = script(
            dir.path(),
            r#"
case "$0 $1" in
    "waydroid status") printf 'Session: RUNNING\nContainer: FROZEN\n' ;;
    "dbus-send --system") exit 7 ;;
    *) exit 2 ;;
esac"#,
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        let error = wait_for_waydroid(command, false, deadline).unwrap_err();
        assert_eq!(error.to_string(), "Failed to unfreeze Waydroid");
        Ok(())
    }

    #[test]
    fn running_skips_launch() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let command = script(
            dir.path(),
            r#"
case "$0 $*" in
    "waydroid status") printf 'Session: RUNNING\nContainer: RUNNING\nIP address: 192.168.240.112\n' ;;
    "waydroid prop get sys.boot_completed") echo 1 ;;
    *) exit 2 ;;
esac"#,
        );
        for start_if_needed in [false, true] {
            let deadline = Instant::now() + Duration::from_secs(5);
            assert_eq!(
                wait_for_waydroid(command, start_if_needed, deadline)?,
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
        let error = wait_for_waydroid(waydroid, true, deadline).unwrap_err();
        assert!(
            error.to_string().contains("session start` exited"),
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
        let error = wait_for_waydroid(waydroid, false, deadline).unwrap_err();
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
