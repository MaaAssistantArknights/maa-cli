//! `maa service`, which lets the service manager of the system run `maa serve`.

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use maa_dirs::{MAA_CLI_EXE, expand_tilde};
use maa_str_ext::ToUtf8String;

use crate::{command::ServiceCommand, context::AppContext, daemon, worker};

const LABEL: &str = "com.loong.maa.serve";
const UNIT: &str = "maa.service";

/// The time that a daemon needs to stop its runs.
const STOP_SECONDS: u64 = 120;

/// The service of the current user in the service manager of the system.
enum Service {
    Launchd { domain: String, plist: PathBuf },
    Systemd { unit: PathBuf },
    TaskScheduler { sid: String, name: String },
}

pub fn run(cx: &AppContext, command: ServiceCommand) -> Result<()> {
    let service = Service::current()?;
    let installed = service.installed()?;
    match command {
        ServiceCommand::Install { idle_timeout } => {
            if installed {
                service.stop(cx)?;
            }
            service.define(cx, idle_timeout)?;
            service.start(cx)?;
        }
        ServiceCommand::Status => {
            let answer = |yes| if yes { "yes" } else { "no" };
            println!("Installed: {}", answer(installed));
            println!("Running: {}", answer(running(cx)?));
        }
        _ if !installed => bail!("The service is not installed"),
        ServiceCommand::Uninstall => {
            service.stop(cx)?;
            service.remove()?;
        }
        ServiceCommand::Restart => {
            service.stop(cx)?;
            service.start(cx)?;
        }
    }
    Ok(())
}

/// Returns whether there is a daemon, which does not have to belong to the service.
pub fn running(cx: &AppContext) -> Result<bool> {
    let client = maa_daemon::Client::connect(cx.dirs().state(), daemon::NAME);
    Ok(!matches!(worker::block_on(client)?, Ok(None)))
}

impl Service {
    fn current() -> Result<Self> {
        Ok(match env::consts::OS {
            "macos" => {
                let dir = expand_tilde(Path::new("~/Library/LaunchAgents"));
                Self::Launchd {
                    domain: format!("gui/{}", checked("id", &["-u"])?),
                    plist: dir.join(format!("{LABEL}.plist")),
                }
            }
            "linux" => {
                let config = env::var_os("XDG_CONFIG_HOME").unwrap_or("~/.config".into());
                Self::Systemd {
                    unit: expand_tilde(Path::new(&config)).join(format!("systemd/user/{UNIT}")),
                }
            }
            "windows" => {
                // "HOST\user","S-1-5-21-…"
                let user = checked("whoami", &["/user", "/fo", "csv", "/nh"])?;
                let sid = user.rsplit(',').next().unwrap_or_default();
                let sid = sid.trim_matches('"').to_owned();
                // All users share the names of tasks.
                let name = format!("maa-serve-{sid}");
                Self::TaskScheduler { sid, name }
            }
            os => bail!("Services are not supported on {os}"),
        })
    }

    fn installed(&self) -> Result<bool> {
        Ok(match self {
            Self::Launchd { plist: path, .. } | Self::Systemd { unit: path } => {
                path.try_exists()?
            }
            Self::TaskScheduler { name, .. } => output("schtasks", &["/Query", "/TN", name])?
                .status
                .success(),
        })
    }

    /// Creates or replaces the definition of the service without starting it.
    fn define(&self, cx: &AppContext, idle_timeout: Option<u64>) -> Result<()> {
        let mut command = vec![program()?, "serve".to_owned()];
        if let Some(seconds) = idle_timeout {
            command.push(format!("--idle-timeout={seconds}"));
        }
        if !matches!(self, Self::Systemd { .. }) {
            let log = cx.dirs().log().join("serve.log").to_utf8_string()?;
            command.push(format!("--log-file={log}"));
        }

        match self {
            Self::Launchd { plist, .. } => write(plist, &agent(&command, &environment()?))?,
            Self::Systemd { unit } => {
                let session = "graphical-session.target";
                let state = ["--user", "show", "--property=ActiveState", session];
                let graphical = checked("systemctl", &state)? == "ActiveState=active";
                let target = if graphical { session } else { "default.target" };
                write(unit, &unit_file(&command, &environment()?, target))?;
                // Unlike `enable`, this removes the link of the previous target.
                checked("systemctl", &["--user", "reenable", UNIT])?;
            }
            Self::TaskScheduler { sid, name } => {
                let dir = tempfile::tempdir()?;
                let path = dir.path().join("task.xml");
                // schtasks does not accept UTF-8.
                let task = format!("\u{feff}{}", task(&command, sid));
                let task: Vec<_> = task.encode_utf16().flat_map(u16::to_le_bytes).collect();
                fs::write(&path, task)?;
                let path = path.to_utf8_string()?;
                checked("schtasks", &["/Create", "/TN", name, "/XML", &path, "/F"])?;
            }
        }
        Ok(())
    }

    /// Removes the definition of the stopped service.
    fn remove(&self) -> Result<()> {
        match self {
            Self::Launchd { plist, .. } => fs::remove_file(plist)?,
            Self::Systemd { unit } => {
                checked("systemctl", &["--user", "disable", UNIT])?;
                fs::remove_file(unit)?;
                checked("systemctl", &["--user", "daemon-reload"])?;
            }
            Self::TaskScheduler { name, .. } => {
                checked("schtasks", &["/Delete", "/TN", name, "/F"])?;
            }
        }
        Ok(())
    }

    /// Starts the service and waits until the daemon can be used.
    fn start(&self, cx: &AppContext) -> Result<()> {
        if running(cx)? {
            bail!("`maa serve` is already running, stop it and run `maa service restart`");
        }
        match self {
            Self::Launchd { domain, plist } => {
                checked("launchctl", &[
                    "bootstrap",
                    domain,
                    &plist.as_path().to_utf8_string()?,
                ])?;
            }
            Self::Systemd { .. } => {
                checked("systemctl", &["--user", "start", UNIT])?;
            }
            Self::TaskScheduler { name, .. } => {
                checked("schtasks", &["/Run", "/TN", name])?;
            }
        }
        wait(30, || running(cx)).context("`maa serve` did not start, run it to see the reason")
    }

    /// Stops the service and waits until the daemon has ended.
    fn stop(&self, cx: &AppContext) -> Result<()> {
        match self {
            Self::Launchd { domain, .. } => {
                let service = format!("{domain}/{LABEL}");
                // This can return before the daemon has ended, and fails if it is not loaded.
                output("launchctl", &["bootout", &service])?;
                wait(STOP_SECONDS + 10, || {
                    Ok(!output("launchctl", &["print", &service])?.status.success())
                })
            }
            Self::Systemd { .. } => checked("systemctl", &["--user", "stop", UNIT]).map(|_| ()),
            Self::TaskScheduler { name, .. } => {
                checked("schtasks", &["/End", "/TN", name])?;
                wait(10, || Ok(!running(cx)?))
            }
        }
        .context("Failed to stop the service")
    }
}

fn wait(seconds: u64, done: impl Fn() -> Result<bool>) -> Result<()> {
    let start = Instant::now();
    while !done()? {
        if start.elapsed() > Duration::from_secs(seconds) {
            bail!("Timed out after {seconds} seconds");
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

fn output(tool: &str, args: &[&str]) -> Result<Output> {
    let output = Command::new(tool).args(args).output();
    output.with_context(|| format!("Failed to run {tool}"))
}

/// Returns what a successful command prints.
fn checked(tool: &str, args: &[&str]) -> Result<String> {
    let output = output(tool, args)?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        bail!("{tool} {} failed: {}", args.join(" "), error.trim());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Returns the path of this program that stays the same when a package manager updates it.
fn program() -> Result<String> {
    let exe = env::current_exe()?;
    let target = dunce::canonicalize(&exe)?;
    let path = env::var_os("PATH").unwrap_or_default();
    let stable = env::split_paths(&path)
        .map(|dir| dir.join(MAA_CLI_EXE))
        .find(|path| path.is_absolute() && dunce::canonicalize(path).is_ok_and(|p| p == target));
    Ok(stable.unwrap_or(exe).to_utf8_string()?)
}

/// Returns the variables that `maa serve` reads.
fn environment() -> Result<Vec<(String, String)>> {
    let mut vars = Vec::new();
    for (name, value) in env::vars_os() {
        let Some(name) = name.to_str().filter(|name| is_needed(name)) else {
            continue;
        };
        let value = value
            .to_utf8_string()
            .with_context(|| format!("Invalid {name}"))?;
        vars.push((name.to_owned(), value));
    }
    Ok(vars)
}

fn is_needed(name: &str) -> bool {
    let proxies = ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY"];
    name == "PATH"
        || name.starts_with("MAA_")
        || (name.starts_with("XDG_") && name.ends_with("_HOME"))
        || proxies.contains(&name.to_ascii_uppercase().as_str())
}

fn write(path: &Path, definition: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    maa_atomic_fs::write_with(path, |file| {
        // The URL of a proxy can contain a password.
        #[cfg(unix)]
        file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        file.write_all(definition.as_bytes())
    })
    .with_context(|| format!("Failed to write {}", path.display()))
}

fn unit_file(command: &[String], environment: &[(String, String)], target: &str) -> String {
    let quote = |value: &str| {
        let value = value.replace('\\', r"\\").replace('"', "\\\"");
        format!("\"{}\"", value.replace('%', "%%"))
    };
    let command: Vec<_> = command.iter().map(|arg| quote(arg)).collect();
    let command = command.join(" ");
    let environment: String = environment
        .iter()
        .map(|(name, value)| format!("Environment={}\n", quote(&format!("{name}={value}"))))
        .collect();
    format!(
        "[Unit]
Description=maa-cli
PartOf={target}
After={target}

[Service]
ExecStart={command}
{environment}KillMode=mixed
TimeoutStopSec={STOP_SECONDS}

[Install]
WantedBy={target}
"
    )
}

fn agent(command: &[String], environment: &[(String, String)]) -> String {
    let command: String = command
        .iter()
        .map(|arg| format!("<string>{}</string>\n", escape(arg)))
        .collect();
    let environment: String = environment
        .iter()
        .map(|(name, value)| format!("<key>{name}</key><string>{}</string>\n", escape(value)))
        .collect();
    // Other process types limit the CPU usage.
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
<key>Label</key><string>{LABEL}</string>
<key>ProgramArguments</key>
<array>
{command}</array>
<key>EnvironmentVariables</key>
<dict>
{environment}</dict>
<key>RunAtLoad</key><true/>
<key>ProcessType</key><string>Interactive</string>
<key>ExitTimeOut</key><integer>{STOP_SECONDS}</integer>
</dict>
</plist>
"#
    )
}

fn task(command: &[String], sid: &str) -> String {
    let program = escape(&command[0]);
    let arguments: Vec<_> = command[1..]
        .iter()
        .map(|arg| format!("\"{arg}\""))
        .collect();
    let arguments = escape(&arguments.join(" "));
    // By default, a task has a low priority, does not start on battery and ends after three days.
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.3" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
<Triggers>
<LogonTrigger><UserId>{sid}</UserId></LogonTrigger>
</Triggers>
<Principals>
<Principal id="User"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType></Principal>
</Principals>
<Settings>
<Priority>4</Priority>
<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
</Settings>
<Actions Context="User">
<Exec><Command>{program}</Command><Arguments>{arguments}</Arguments></Exec>
</Actions>
</Task>
"#
    )
}

/// Escapes text in XML.
fn escape(text: &str) -> String {
    let text = text.replace('&', "&amp;");
    text.replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn command() -> [String; 3] {
        ["/a & b/100%/maa", "serve", "--idle-timeout=0"].map(String::from)
    }

    fn environment() -> [(String, String); 1] {
        [("PATH".to_owned(), r#"/a & b:\"100%""#.to_owned())]
    }

    #[test]
    fn systemd_unit() {
        let unit = unit_file(&command(), &environment(), "default.target");
        assert!(unit.contains(r#"ExecStart="/a & b/100%%/maa" "serve" "--idle-timeout=0""#));
        assert!(unit.contains(r#"Environment="PATH=/a & b:\\\"100%%\"""#));
        assert!(unit.ends_with("WantedBy=default.target\n"));
    }

    #[test]
    fn launch_agent() {
        let agent = agent(&command(), &environment());
        assert!(agent.contains("<string>/a &amp; b/100%/maa</string>\n<string>serve</string>"));
        assert!(agent.contains(r#"<key>PATH</key><string>/a &amp; b:\"100%"</string>"#));
    }

    #[test]
    fn scheduled_task() {
        let task = task(&command(), "S-1-5-21");
        assert!(task.contains("<Command>/a &amp; b/100%/maa</Command>"));
        assert!(task.contains(r#"<Arguments>"serve" "--idle-timeout=0"</Arguments>"#));
        assert_eq!(task.matches("<UserId>S-1-5-21</UserId>").count(), 2);
    }

    #[test]
    fn needed_variables() {
        for name in [
            "PATH",
            "MAA_CONFIG_DIR",
            "XDG_STATE_HOME",
            "https_proxy",
            "NO_PROXY",
        ] {
            assert!(is_needed(name), "{name}");
        }
        for name in ["HOME", "XDG_RUNTIME_DIR", "SSH_AUTH_SOCK"] {
            assert!(!is_needed(name), "{name}");
        }
    }
}
