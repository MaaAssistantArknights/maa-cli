//! Installs `maa serve` for the current user.

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use maa_dirs::{MAA_CLI_EXE, expand_tilde};
use maa_str_ext::ToUtf8String;

use crate::{
    command::ServiceCommand::{self, Install, Status, Uninstall},
    context::AppContext,
    daemon, worker,
};

const LABEL: &str = "com.loong.maa.serve";
const UNIT: &str = "maa.service";

enum Service {
    Launchd(PathBuf),
    Systemd(PathBuf),
    Task(String),
}

impl Service {
    fn current(os: &str) -> Result<Self> {
        Ok(match os {
            "macos" => Self::Launchd(
                expand_tilde(Path::new("~/Library/LaunchAgents")).join(format!("{LABEL}.plist")),
            ),
            "linux" => {
                let config = env::var_os("XDG_CONFIG_HOME")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .unwrap_or_else(|| expand_tilde(Path::new("~/.config")).into_owned());
                Self::Systemd(config.join("systemd/user").join(UNIT))
            }
            "windows" => {
                // The account name can be in a local code page. The SID is ASCII.
                let user = checked("whoami", &["/user", "/fo", "csv", "/nh"])?;
                let (_, sid) = user
                    .rsplit_once(',')
                    .context("Missing SID in whoami output")?;
                let sid = sid.trim_matches('"');
                ensure!(sid.starts_with("S-"), "Invalid SID in whoami output");
                Self::Task(sid.to_owned())
            }
            _ => bail!("User services are not supported on {os}"),
        })
    }

    fn installed(&self) -> Result<bool> {
        match self {
            Self::Launchd(path) | Self::Systemd(path) => Ok(path.try_exists()?),
            Self::Task(sid) => {
                let tasks = checked("schtasks", &["/Query", "/FO", "CSV", "/NH"])?;
                let name = format!(r#""\maa-{sid}","#);
                Ok(tasks.lines().any(|line| line.starts_with(&name)))
            }
        }
    }

    fn manage(&self, cx: &AppContext, command: ServiceCommand) -> Result<()> {
        let installed = self.installed()?;
        match command {
            Status => {
                if matches!(self, Self::Systemd(_)) {
                    checked("systemctl", &["--user", "show", "--property=Version"])?;
                }
                let running = running(cx)?;
                println!("Service installed: {installed}\nDaemon running: {running}");
                return Ok(());
            }
            Install { .. } => {}
            _ => ensure!(installed, "The service is not installed"),
        }
        match self {
            Self::Launchd(path) => launchd(path, command, cx),
            Self::Systemd(path) => systemd(path, command),
            Self::Task(sid) => scheduler(sid, command, installed, cx),
        }
    }
}

pub fn run(cx: &AppContext, command: ServiceCommand) -> Result<()> {
    Service::current(env::consts::OS)?.manage(cx, command)
}

fn running(cx: &AppContext) -> Result<bool> {
    match worker::block_on(maa_daemon::Client::connect(cx.dirs().state(), daemon::NAME))? {
        Ok(client) => Ok(client.is_some()),
        Err(maa_daemon::ClientError::OtherVersion(_)) => Ok(true),
        Err(error) => Err(error.into()),
    }
}

#[cfg(feature = "cli_installer")]
pub fn restart_hint(cx: &AppContext) -> Option<&'static str> {
    if !running(cx).ok()? {
        return None;
    }
    let installed = Service::current(env::consts::OS).and_then(|s| s.installed());
    Some(if installed.unwrap_or(false) {
        "Restart the daemon with `maa service restart` to use the new version."
    } else {
        "Restart `maa serve` to use the new version."
    })
}

fn output(tool: &str, args: &[&str]) -> Result<Output> {
    Command::new(tool)
        .args(args)
        .output()
        .with_context(|| format!("Failed to run {tool}"))
}

fn checked(tool: &str, args: &[&str]) -> Result<String> {
    let result = output(tool, args)?;
    if !result.status.success() {
        let status = result.status;
        let error = String::from_utf8_lossy(&result.stderr);
        bail!("{tool} {args:?} failed ({status}): {error}");
    }
    Ok(String::from_utf8_lossy(&result.stdout).trim().to_owned())
}

fn program() -> Result<String> {
    let exe = env::current_exe()?;
    let target = dunce::canonicalize(&exe)?;
    let path = env::var_os("PATH").unwrap_or_default();
    for dir in env::split_paths(&path).filter(|p| p.is_absolute()) {
        let candidate = dir.join(MAA_CLI_EXE);
        if dunce::canonicalize(&candidate).is_ok_and(|p| p == target) {
            return Ok(candidate.to_utf8_string()?);
        }
    }
    Ok(exe.to_utf8_string()?)
}

fn environment() -> Result<Vec<(String, String)>> {
    let mut vars = Vec::new();
    for (key, value) in env::vars_os() {
        let Some(name) = key.to_str() else { continue };
        let proxy = matches!(
            name.to_ascii_uppercase().as_str(),
            "HTTP_PROXY" | "HTTPS_PROXY" | "ALL_PROXY" | "NO_PROXY"
        );
        let maa = name.starts_with("MAA_") && name.ends_with("_DIR");
        let xdg = matches!(
            name,
            "XDG_CONFIG_HOME" | "XDG_DATA_HOME" | "XDG_CACHE_HOME" | "XDG_STATE_HOME"
        );
        if name == "PATH" || maa || xdg || proxy {
            let value = value
                .to_utf8_string()
                .with_context(|| format!("Invalid UTF-8 in {name}"))?;
            vars.push((name.to_owned(), value));
        }
    }
    Ok(vars)
}

fn write(path: &Path, definition: String) -> Result<()> {
    fs::create_dir_all(path.parent().context("Missing service directory")?)?;
    maa_atomic_fs::write_with(path, |file| {
        // Proxy URLs can include credentials.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(definition.as_bytes())
    })?;
    Ok(())
}

fn systemd(path: &Path, command: ServiceCommand) -> Result<()> {
    if let Install { idle_timeout } = command {
        let args = ["--user", "is-active", "graphical-session.target"];
        let active = output("systemctl", &args).context("Linux services require systemd --user")?;
        let graphical = match active.status.code() {
            Some(0) => true,
            Some(3 | 4) => false,
            _ => bail!(
                "Cannot reach systemd --user: {}",
                String::from_utf8_lossy(&active.stderr)
            ),
        };
        let definition = unit(&program()?, idle_timeout, &environment()?, graphical);
        write(path, definition)?;
        // Remove the old target's link if the installation changed sessions.
        checked("systemctl", &["--user", "reenable", UNIT])?;
    }
    if matches!(command, Uninstall) {
        checked("systemctl", &["--user", "stop", UNIT])?;
        checked("systemctl", &["--user", "disable", UNIT])?;
        fs::remove_file(path)?;
        checked("systemctl", &["--user", "daemon-reload"])?;
    } else {
        checked("systemctl", &["--user", "restart", UNIT])?;
    }
    Ok(())
}

fn launchd(path: &Path, command: ServiceCommand, cx: &AppContext) -> Result<()> {
    let domain = format!("gui/{}", checked("id", &["-u"])?);
    let service = format!("{domain}/{LABEL}");
    let loaded = || -> Result<bool> {
        let result = output("launchctl", &["print", &service])?;
        match result.status.code() {
            Some(0) => Ok(true),
            Some(113) => Ok(false), // Could not find service
            _ => bail!(
                "Cannot query {service}: {}",
                String::from_utf8_lossy(&result.stderr)
            ),
        }
    };
    let was_loaded = loaded()?;
    if let Install { idle_timeout } = command {
        let log = cx.dirs().log().join("serve.log").to_utf8_string()?;
        let definition = plist(&program()?, idle_timeout, &environment()?, &log)?;
        write(path, definition)?;
    }
    if was_loaded {
        checked("launchctl", &["bootout", &service])?;
        // bootout can return while the old job is still stopping.
        let start = std::time::Instant::now();
        while loaded()? {
            ensure!(
                start.elapsed() < Duration::from_secs(125),
                "Timed out stopping {service}"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    if matches!(command, Uninstall) {
        fs::remove_file(path)?;
    } else {
        let path = path.to_utf8_string()?;
        checked("launchctl", &["bootstrap", &domain, &path])?;
    }
    Ok(())
}

fn scheduler(sid: &str, command: ServiceCommand, installed: bool, cx: &AppContext) -> Result<()> {
    let name = format!("maa-{sid}");
    if installed {
        checked("schtasks", &["/End", "/TN", &name])?;
    }
    if let Install { idle_timeout } = command {
        let log = cx.dirs().log().join("serve.log").to_utf8_string()?;
        let xml = task(&program()?, idle_timeout, sid, &log);
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("maa.xml");
        maa_atomic_fs::write(&path, xml)?;
        let path = path.to_utf8_string()?;
        checked("schtasks", &["/Create", "/TN", &name, "/XML", &path, "/F"])?;
        eprintln!("Task Scheduler uses the login environment, ignoring shell variables.");
    }
    if matches!(command, Uninstall) {
        checked("schtasks", &["/Delete", "/TN", &name, "/F"])?;
    } else {
        checked("schtasks", &["/Run", "/TN", &name])?;
    }
    Ok(())
}

fn timeout(seconds: Option<u64>) -> String {
    seconds
        .map(|n| format!(" --idle-timeout {n}"))
        .unwrap_or_default()
}

fn unit(exe: &str, seconds: Option<u64>, vars: &[(String, String)], graphical: bool) -> String {
    fn escape(value: &str) -> String {
        value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('%', "%%")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
    }
    let target = if graphical {
        "graphical-session.target"
    } else {
        "default.target"
    };
    // The ':' prefix disables substitution of $ in the executable path.
    let exe = escape(exe);
    let args = timeout(seconds);
    let mut unit = format!(
        "[Unit]\nPartOf={target}\n\n[Service]\nExecStart=\":{exe}\" serve{args}\nKillMode=mixed\nTimeoutStopSec=120\n"
    );
    for (key, value) in vars {
        let assignment = escape(&format!("{key}={value}"));
        unit.push_str(&format!("Environment=\"{assignment}\"\n"));
    }
    unit.push_str(&format!("\n[Install]\nWantedBy={target}\n"));
    unit
}

fn xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\r', "&#13;")
}

fn plist(exe: &str, seconds: Option<u64>, vars: &[(String, String)], log: &str) -> Result<String> {
    let exe = xml(exe);
    let log = xml(log);
    let mut args = String::new();
    if let Some(n) = seconds {
        args = format!("<string>--idle-timeout</string><string>{n}</string>");
    }
    let mut env = String::new();
    for (key, value) in vars {
        let (key, value) = (xml(key), xml(value));
        env.push_str(&format!("<key>{key}</key><string>{value}</string>\n"));
    }
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>{LABEL}</string>
<key>ProgramArguments</key><array>
<string>{exe}</string><string>serve</string>{args}<string>--log-file={log}</string>
</array>
<key>EnvironmentVariables</key><dict>
{env}</dict>
<key>RunAtLoad</key><true/>
<key>ExitTimeOut</key><integer>120</integer>
</dict></plist>
"#
    );
    ensure!(
        !plist.contains(['\u{fffe}', '\u{ffff}'])
            && !plist.contains(|c: char| c < ' ' && c != '\n' && c != '\t'),
        "A path or environment variable contains a character forbidden in XML"
    );
    Ok(plist)
}

fn task(exe: &str, seconds: Option<u64>, sid: &str, log: &str) -> String {
    let (exe, log, args) = (xml(exe), xml(log), timeout(seconds));
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Task version="1.3" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
<Triggers><LogonTrigger>
<ExecutionTimeLimit>PT0S</ExecutionTimeLimit><UserId>{sid}</UserId>
</LogonTrigger></Triggers>
<Principals><Principal id="User">
<UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel>
</Principal></Principals>
<Settings>
<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
</Settings>
<Actions Context="User"><Exec>
<Command>{exe}</Command><Arguments>serve{args} "--log-file={log}"</Arguments>
</Exec></Actions>
</Task>
"#
    )
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests;
