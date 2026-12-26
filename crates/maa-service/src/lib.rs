#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Commands run at login or at fixed times by launchd, systemd or Task Scheduler.

use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Output},
    thread,
    time::{Duration, Instant},
};

use Manager::*;
use jiff::{
    ZonedDateTime,
    civil::{DateTime, Time},
};
use maa_dirs::expand_tilde;
use maa_str_ext::ToUtf8String;

/// An error accessing a service or its definition.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Services are not supported on {0}")]
    Unsupported(&'static str),
    #[error("Task Scheduler cannot store environment variables")]
    Environment,
    #[error("Failed to run {0}")]
    Run(&'static str, #[source] io::Error),
    #[error("{command} failed: {stderr}")]
    Failed { command: String, stderr: String },
    #[error("Timed out after {0} seconds")]
    Timeout(u64),
    #[error("Failed to write {}", .0.display())]
    Write(PathBuf, #[source] io::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Utf8(#[from] maa_str_ext::Error),
}

type Result<T> = std::result::Result<T, Error>;

/// A command to run as the current user.
pub struct Definition {
    /// A single line identifying the command in the service manager.
    pub description: String,
    /// The absolute path of the executable.
    pub program: String,
    /// The arguments, excluding the program itself.
    pub args: Vec<String>,
    /// The file to which launchd appends standard output and error. Ignored elsewhere.
    pub log: String,
    /// The variables to save with the service. Must be empty on Windows.
    pub environment: Vec<(String, String)>,
    /// Seconds to allow for shutdown. Capped at 60 on macOS and ignored on Windows.
    pub stop_seconds: u64,
}

/// A service of the current user, whether installed or not.
pub struct Service {
    name: String,
    manager: Manager,
}

enum Manager {
    Launchd { domain: String, plist: PathBuf },
    Systemd { unit: PathBuf },
    TaskScheduler { sid: String },
}

#[derive(Clone, Copy)]
enum Trigger<'a> {
    Login,
    Daily(&'a [Time]),
}

fn agents() -> PathBuf {
    expand_tilde(Path::new("~/Library/LaunchAgents")).into_owned()
}

fn units() -> PathBuf {
    let config = env::var_os("XDG_CONFIG_HOME").unwrap_or("~/.config".into());
    expand_tilde(Path::new(&config)).join("systemd/user")
}

impl Service {
    /// Identifies a service by its short name.
    ///
    /// Use a trusted identifier suitable for a file name and a service name.
    ///
    /// # Errors
    ///
    /// Fails on unsupported systems or if the current user cannot be identified.
    ///
    /// # Panics
    ///
    /// Panics if a path needs the home directory and it cannot be determined.
    pub fn new(name: &str) -> Result<Self> {
        Self::named(name, "service")
    }

    fn daily(name: &str) -> Result<Self> {
        Self::named(&format!("schedule-{name}"), "timer")
    }

    fn named(name: &str, unit_type: &str) -> Result<Self> {
        let (name, manager) = match env::consts::OS {
            "macos" => {
                let label = format!("com.loong.maa.{name}");
                let domain = format!("gui/{}", checked("id", &["-u"])?);
                let plist = agents().join(format!("{label}.plist"));
                (label, Launchd { domain, plist })
            }
            "linux" => {
                let name = format!("maa-{name}.{unit_type}");
                let unit = units().join(&name);
                (name, Systemd { unit })
            }
            "windows" => {
                // The last word of the output is the security identifier.
                let user = checked("whoami", &["/user"])?;
                let sid = user.split_whitespace().next_back().unwrap_or_default();
                // All users share the names of tasks.
                (format!("maa-{name}-{sid}"), TaskScheduler {
                    sid: sid.into(),
                })
            }
            os => return Err(Error::Unsupported(os)),
        };
        Ok(Self { name, manager })
    }

    /// Returns whether the service has a definition, even if it is stopped.
    pub fn installed(&self) -> Result<bool> {
        Ok(match &self.manager {
            Launchd { plist: path, .. } | Systemd { unit: path } => path.try_exists()?,
            TaskScheduler { .. } => output("schtasks", &["/Query", "/TN", &self.name])?
                .status
                .success(),
        })
    }

    /// Installs or replaces the definition without starting the service.
    ///
    /// Call [`stop`](Self::stop) before replacing an installed service.
    ///
    /// # Errors
    ///
    /// Fails if the definition cannot be saved or registered, or if it includes
    /// environment variables on Windows.
    pub fn install(&self, definition: &Definition) -> Result<()> {
        self.register(definition, Trigger::Login)
    }

    fn register(&self, definition: &Definition, trigger: Trigger) -> Result<()> {
        let name = &self.name;
        match &self.manager {
            Launchd { plist, .. } => {
                // launchd creates the log file, but not its parent directory.
                ensure_parent(Path::new(&definition.log))?;
                write(plist, &agent(definition, name, trigger))?;
            }
            Systemd { unit } => {
                let session = "graphical-session.target";
                let state = ["--user", "show", "--property=ActiveState", session];
                let graphical = checked("systemctl", &state)? == "ActiveState=active";
                let target = if graphical { session } else { "default.target" };
                let service = unit.with_extension("service");
                write(&service, &unit_file(definition, target, trigger))?;
                if let Trigger::Daily(times) = trigger {
                    write(unit, &timer_file(times, target, &definition.description))?;
                }
                // Unlike `enable`, this removes the link of the previous target.
                checked("systemctl", &["--user", "reenable", name])?;
                if !graphical && linger_disabled() {
                    log::warn!(
                        "This command only runs while you are logged in. Run `loginctl enable-linger` \
                         to allow it to run after logout."
                    );
                }
            }
            TaskScheduler { sid } => {
                // schtasks /Create requires UTF-16 with a byte order mark.
                let task = task(definition, sid, trigger, ZonedDateTime::now().datetime())?;
                let xml = format!("\u{feff}{task}");
                let dir = tempfile::tempdir()?;
                let path = dir.path().join("task.xml");
                let bytes: Vec<_> = xml.encode_utf16().flat_map(u16::to_le_bytes).collect();
                fs::write(&path, bytes)?;
                let path = path.to_utf8_string()?;
                checked("schtasks", &["/Create", "/TN", name, "/XML", &path, "/F"])?;
            }
        }
        Ok(())
    }

    /// Removes the definition of the stopped service.
    pub fn uninstall(&self) -> Result<()> {
        match &self.manager {
            Launchd { plist, .. } => fs::remove_file(plist)?,
            Systemd { unit } => {
                checked("systemctl", &["--user", "disable", &self.name])?;
                if self.name.ends_with(".timer") {
                    fs::remove_file(unit.with_extension("service"))?;
                }
                fs::remove_file(unit)?;
                checked("systemctl", &["--user", "daemon-reload"])?;
            }
            TaskScheduler { .. } => {
                checked("schtasks", &["/Delete", "/TN", &self.name, "/F"])?;
            }
        }
        Ok(())
    }

    /// Returns whether Task Scheduler has finished running the previous instance.
    ///
    /// Task Scheduler ignores a start request while an instance is still running.
    ///
    /// # Errors
    ///
    /// Fails if PowerShell cannot query the task.
    #[cfg(windows)]
    pub fn ready(&self) -> Result<bool> {
        let name = self.name.replace('\'', "''");
        let query = format!(
            r"(Get-ScheduledTask -TaskPath '\' -TaskName '{name}' -ErrorAction Stop).State -eq 'Ready'"
        );
        let args = ["-NoProfile", "-NonInteractive", "-Command", &query];
        Ok(checked("powershell", &args)? == "True")
    }

    /// Asks the service manager to start the program without waiting for it to be ready.
    pub fn start(&self) -> Result<()> {
        match &self.manager {
            Launchd { domain, plist } => {
                // The agent stays loaded if the program exits on its own.
                let service = format!("{domain}/{}", self.name);
                if output("launchctl", &["print", &service])?.status.success() {
                    checked("launchctl", &["kickstart", &service])
                } else {
                    let path = plist.as_path().to_utf8_string()?;
                    checked("launchctl", &["bootstrap", domain, &path])
                }
            }
            Systemd { .. } => checked("systemctl", &["--user", "start", &self.name]),
            TaskScheduler { .. } => checked("schtasks", &["/Run", "/TN", &self.name]),
        }?;
        Ok(())
    }

    /// Stops the service and waits for the program to exit on Linux and macOS.
    ///
    /// On Windows, Task Scheduler forcibly terminates the program and may return
    /// before it exits. Wait for it to exit before starting it again.
    ///
    /// # Errors
    ///
    /// Fails if the service manager cannot stop the service or launchd takes too long to unload it.
    pub fn stop(&self) -> Result<()> {
        match &self.manager {
            Launchd { domain, .. } => {
                const TIMEOUT: u64 = 130;
                let service = format!("{domain}/{}", self.name);
                // bootout can return early (even with error 36) and fails for an unloaded agent.
                output("launchctl", &["bootout", &service])?;
                let start = Instant::now();
                while output("launchctl", &["print", &service])?.status.success() {
                    if start.elapsed() > Duration::from_secs(TIMEOUT) {
                        return Err(Error::Timeout(TIMEOUT));
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
            Systemd { .. } => {
                checked("systemctl", &["--user", "stop", &self.name])?;
                if self.name.ends_with(".timer") {
                    // A replacement must not catch up on times before it was added.
                    checked("systemctl", &[
                        "--user",
                        "clean",
                        "--what=state",
                        &self.name,
                    ])?;
                }
            }
            TaskScheduler { .. } => {
                checked("schtasks", &["/End", "/TN", &self.name])?;
            }
        }
        Ok(())
    }
}

/// Schedules a command at the given local times every day, replacing any previous schedule.
///
/// Use a trusted name suitable for files and services. Replacing a launch agent stops its
/// running command. On Linux and Windows the command continues.
///
/// # Errors
///
/// Fails if the system cannot register the schedule or identify the current user.
///
/// # Panics
///
/// Panics if a path needs the home directory and it cannot be determined.
pub fn schedule(name: &str, mut definition: Definition, times: &[Time]) -> Result<()> {
    let hours: Vec<_> = times
        .iter()
        .map(|t| t.strftime("%H:%M").to_string())
        .collect();
    definition.description = format!("{}\t{}", hours.join(" "), definition.description);
    let service = Service::daily(name)?;
    // Task Scheduler activates the triggers on registration. /Run would start the command.
    if !cfg!(windows) && service.installed()? {
        service.stop()?;
    }
    service.register(&definition, Trigger::Daily(times))?;
    if !cfg!(windows) {
        service.start()?;
    }
    Ok(())
}

/// Removes a daily schedule, stopping its running command only on macOS.
///
/// Use a trusted name suitable for files and services.
///
/// # Errors
///
/// Fails if the system cannot find or remove the schedule.
///
/// # Panics
///
/// Panics if a path needs the home directory and it cannot be determined.
pub fn unschedule(name: &str) -> Result<()> {
    let service = Service::daily(name)?;
    if !cfg!(windows) {
        service.stop()?;
    }
    service.uninstall()
}

fn linger_disabled() -> bool {
    checked("id", &["-u"])
        .and_then(|uid| checked("loginctl", &["show-user", &uid, "--property=Linger"]))
        .is_ok_and(|value| value == "Linger=no")
}

/// Lists the current user's daily schedules by name and saved description.
///
/// Editing the command or trigger by hand does not update its description.
///
/// # Errors
///
/// Fails if the registered definitions cannot be read.
///
/// # Panics
///
/// Panics if a path needs the home directory and it cannot be determined.
pub fn schedules() -> Result<Vec<String>> {
    let (dir, prefix, suffix) = match env::consts::OS {
        "macos" => (agents(), "com.loong.maa.schedule-", ".plist"),
        "linux" => (units(), "maa-schedule-", ".timer"),
        "windows" => {
            // schtasks does not specify its output encoding. Request UTF-8 explicitly.
            let script = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
Get-ScheduledTask | Where-Object { $_.TaskPath -eq '\' -and $_.TaskName -like "maa-schedule-*-$sid" } | ForEach-Object {
    $name = $_.TaskName -replace '^maa-schedule-' -replace "-$sid$"
    "$name`t$($_.Description)".TrimEnd()
}"#;
            let args = ["-NoProfile", "-NonInteractive", "-Command", script];
            let list = checked("powershell", &args)?;
            return Ok(list.lines().map(String::from).collect());
        }
        os => return Err(Error::Unsupported(os)),
    };
    let mut list = Vec::new();
    if !dir.try_exists()? {
        return Ok(list);
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let file_name = entry.file_name();
        let Some(name) = file_name
            .to_str()
            .and_then(|s| s.strip_prefix(prefix)?.strip_suffix(suffix))
        else {
            continue;
        };
        let file = fs::read(entry.path())?;
        list.push(match str::from_utf8(&file).ok().and_then(description) {
            Some(line) => format!("{name}\t{line}"),
            None => name.to_owned(),
        });
    }
    list.sort();
    Ok(list)
}

fn description(file: &str) -> Option<String> {
    file.lines().find_map(|line| {
        if let Some(text) = line.strip_prefix("Description=") {
            return Some(text.replace("%%", "%"));
        }
        let text = line
            .strip_prefix("<key>Comment</key><string>")?
            .strip_suffix("</string>")?;
        Some(unescape(text))
    })
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn output(tool: &'static str, args: &[&str]) -> Result<Output> {
    Command::new(tool)
        .args(args)
        .output()
        .map_err(|e| Error::Run(tool, e))
}

fn checked(tool: &'static str, args: &[&str]) -> Result<String> {
    let output = output(tool, args)?;
    if !output.status.success() {
        return Err(Error::Failed {
            command: format!("{tool} {}", args.join(" ")),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn ensure_parent(path: &Path) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    Ok(())
}

fn write(path: &Path, definition: &str) -> Result<()> {
    ensure_parent(path)?;
    maa_atomic_fs::write_with(path, |file| {
        // Environment variables can contain passwords.
        #[cfg(unix)]
        file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        file.write_all(definition.as_bytes())
    })
    .map_err(|e| Error::Write(path.to_owned(), e))
}

impl Definition {
    fn command(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.program).chain(&self.args)
    }
}

fn timer_file(times: &[Time], target: &str, description: &str) -> String {
    let description = description.replace('%', "%%");
    let calendar: String = times
        .iter()
        .map(|time| format!("OnCalendar={}\n", time.strftime("%H:%M")))
        .collect();
    format!(
        "[Unit]
Description={description}
PartOf={target}

[Timer]
{calendar}Persistent=true

[Install]
WantedBy={target}
"
    )
}

fn unit_file(definition: &Definition, target: &str, trigger: Trigger) -> String {
    let quote = |value: &str| {
        let value = value.replace('\\', r"\\").replace('"', "\\\"");
        format!("\"{}\"", value.replace('%', "%%"))
    };
    let command: Vec<_> = definition.command().map(|arg| quote(arg)).collect();
    let command = command.join(" ").replace('$', "$$");
    let environment: String = definition
        .environment
        .iter()
        .map(|(name, value)| format!("Environment={}\n", quote(&format!("{name}={value}"))))
        .collect();
    let seconds = definition.stop_seconds;
    let description = definition.description.replace('%', "%%");
    // Only the service can wait for the session. Timers must precede timers.target.
    let (session, restart, install) = match trigger {
        Trigger::Login => (
            format!("PartOf={target}\n"),
            "Restart=on-success\n",
            format!("\n[Install]\nWantedBy={target}\n"),
        ),
        Trigger::Daily(_) => (String::new(), "", String::new()),
    };
    // What the program has started and left running, such as Waydroid, does not end with it.
    format!(
        "[Unit]
Description={description}
{session}After={target}

[Service]
ExecStart={command}
{environment}{restart}KillMode=process
TimeoutStopSec={seconds}
{install}"
    )
}

fn agent(definition: &Definition, label: &str, trigger: Trigger) -> String {
    let trigger = match trigger {
        Trigger::Login => "<key>RunAtLoad</key><true/>\n\
            <key>KeepAlive</key><dict><key>SuccessfulExit</key><true/></dict>"
            .to_owned(),
        Trigger::Daily(times) => {
            let intervals: String = times.iter().map(|time| {
                let (hour, minute) = (time.hour(), time.minute());
                format!("<dict><key>Hour</key><integer>{hour}</integer><key>Minute</key><integer>{minute}</integer></dict>\n")
            }).collect();
            format!("<key>StartCalendarInterval</key>\n<array>\n{intervals}</array>")
        }
    };
    let command: String = definition
        .command()
        .map(|arg| format!("<string>{}</string>\n", escape(arg)))
        .collect();
    let environment: String = definition
        .environment
        .iter()
        .map(|(name, value)| format!("<key>{name}</key><string>{}</string>\n", escape(value)))
        .collect();
    let seconds = definition.stop_seconds.min(60);
    let log = escape(&definition.log);
    let description = escape(&definition.description);
    // Other process types limit the CPU usage.
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
<key>Label</key><string>{label}</string>
<key>Comment</key><string>{description}</string>
<key>ProgramArguments</key>
<array>
{command}</array>
<key>EnvironmentVariables</key>
<dict>
{environment}</dict>
{trigger}
<key>StandardOutPath</key><string>{log}</string>
<key>StandardErrorPath</key><string>{log}</string>
<key>ProcessType</key><string>Interactive</string>
<key>ExitTimeOut</key><integer>{seconds}</integer>
</dict>
</plist>
"#
    )
}

fn task(definition: &Definition, sid: &str, trigger: Trigger, now: DateTime) -> Result<String> {
    if !definition.environment.is_empty() {
        return Err(Error::Environment);
    }
    let (triggers, settings) = match trigger {
        Trigger::Login => (
            format!("<LogonTrigger><UserId>{sid}</UserId></LogonTrigger>"),
            "",
        ),
        Trigger::Daily(times) => {
            let mut triggers = String::new();
            for &time in times {
                let mut date = now.date();
                if time <= now.time() {
                    date = date.tomorrow().map_err(io::Error::other)?;
                }
                triggers.push_str(&format!(
                    "<CalendarTrigger><StartBoundary>{date}T{time}</StartBoundary>\
                     <ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay></CalendarTrigger>\n"
                ));
            }
            (triggers, "<StartWhenAvailable>true</StartWhenAvailable>")
        }
    };
    let description = escape(&definition.description);
    let program = escape(&definition.program);
    let arguments: Vec<_> = definition.args.iter().map(|arg| windows_arg(arg)).collect();
    let arguments = escape(&arguments.join(" "));
    // By default, a task has a low priority, does not start on battery and ends after three days.
    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.3" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
<RegistrationInfo><Description>{description}</Description></RegistrationInfo>
<Triggers>
{triggers}
</Triggers>
<Principals>
<Principal id="User"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType></Principal>
</Principals>
<Settings>
{settings}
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
    ))
}

fn windows_arg(arg: &str) -> String {
    // Backslashes must be doubled before a quote, including the closing quote.
    let mut quoted = String::from("\"");
    for (i, part) in arg.split('"').enumerate() {
        if i > 0 {
            quoted.push_str("\\\"");
        }
        quoted.push_str(part);
        quoted.push_str(&part[part.trim_end_matches('\\').len()..]);
    }
    quoted.push('"');
    quoted
}

/// Escapes text in XML.
fn escape(text: &str) -> String {
    let text = text.replace('&', "&amp;");
    text.replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use jiff::civil::{date, time};

    use super::*;

    fn definition() -> Definition {
        Definition {
            description: "04:30 16:30\tmaa run a&b --batch -S value=<100%>".into(),
            program: "/a & b/100%/maa".into(),
            args: vec!["run".into(), "a b".into()],
            log: "/a & b/run.log".into(),
            environment: vec![("PATH".into(), r#"/a & b:\"100%""#.into())],
            stop_seconds: 120,
        }
    }

    #[test]
    fn systemd_unit() {
        let unit = unit_file(&definition(), "default.target", Trigger::Login);
        assert!(unit.contains(r#"ExecStart="/a & b/100%%/maa" "run" "a b""#));
        assert!(unit.contains(r#"Environment="PATH=/a & b:\\\"100%%\"""#));
        assert!(unit.contains("Restart=on-success\n"));
        assert!(unit.contains("KillMode=process\n"));
        assert!(unit.contains("TimeoutStopSec=120\n"));
        assert!(unit.ends_with("WantedBy=default.target\n"));
    }

    #[test]
    fn launch_agent() {
        let mut def = definition();
        let plist = agent(&def, "com.loong.maa.test", Trigger::Login);
        assert!(plist.contains("<key>Label</key><string>com.loong.maa.test</string>"));
        assert!(plist.contains("<string>/a &amp; b/100%/maa</string>\n<string>run</string>"));
        assert!(plist.contains(r#"<key>PATH</key><string>/a &amp; b:\"100%"</string>"#));
        assert!(
            plist.contains("<key>KeepAlive</key><dict><key>SuccessfulExit</key><true/></dict>")
        );
        assert!(plist.contains("<key>ExitTimeOut</key><integer>60</integer>"));
        assert!(plist.contains("<key>StandardOutPath</key><string>/a &amp; b/run.log</string>"));
        assert!(plist.contains("<key>StandardErrorPath</key><string>/a &amp; b/run.log</string>"));
        def.stop_seconds = 15;
        assert!(
            agent(&def, "test", Trigger::Login)
                .contains("<key>ExitTimeOut</key><integer>15</integer>")
        );
    }

    #[test]
    fn installed_does_not_parse_the_definition() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("service");
        fs::write(&path, [0xff])?;
        for manager in [
            Launchd {
                domain: String::new(),
                plist: path.clone(),
            },
            Systemd { unit: path.clone() },
        ] {
            let service = Service {
                name: "test".into(),
                manager,
            };
            assert!(service.installed()?);
        }
        Ok(())
    }

    #[test]
    fn daily_timer() {
        let mut def = definition();
        def.args.push("$HOME".into());
        let times = [time(4, 30, 0, 0), time(16, 30, 0, 0)];
        let unit = unit_file(&def, "graphical-session.target", Trigger::Daily(&times));
        assert!(!unit.contains("Restart="));
        assert!(!unit.contains("[Install]"));
        assert!(unit.contains("After=graphical-session.target"));
        assert!(unit.contains(r#""$$HOME""#));
        let timer = timer_file(&times, "graphical-session.target", &def.description);
        assert!(timer.contains("PartOf=graphical-session.target"));
        assert!(!timer.contains("After="));
        assert!(timer.contains("OnCalendar=04:30\nOnCalendar=16:30\nPersistent=true"));
        assert!(timer.ends_with("WantedBy=graphical-session.target\n"));
        assert!(timer.contains("<100%%>"));
        assert_eq!(description(&timer), Some(def.description));
        assert_eq!(description("[Timer]"), None);
    }

    #[test]
    fn daily_agent() {
        let def = definition();
        let times = [time(4, 30, 0, 0), time(16, 30, 0, 0)];
        let plist = agent(&def, "com.loong.maa.schedule-test", Trigger::Daily(&times));
        assert!(!plist.contains("KeepAlive"));
        assert!(!plist.contains("RunAtLoad"));
        assert!(plist.contains("<key>StartCalendarInterval</key>"));
        assert_eq!(plist.matches("<key>Hour</key>").count(), 2);
        assert!(plist.contains("a&amp;b --batch -S value=&lt;100%&gt;"));
        assert_eq!(description(&plist), Some(def.description));
        assert_eq!(description("<key>Comment</key>"), None);
    }

    #[test]
    fn daily_task() -> Result<()> {
        let mut def = definition();
        def.environment.clear();
        let times = [time(4, 30, 0, 0), time(16, 30, 0, 0)];
        let now = date(2026, 12, 31).at(4, 30, 0, 0);
        let xml = task(&def, "S-1-5-21", Trigger::Daily(&times), now)?;
        assert!(xml.contains("a&amp;b --batch -S value=&lt;100%&gt;"));
        let saved = xml
            .split_once("<Description>")
            .and_then(|(_, rest)| rest.split_once("</Description>"));
        assert_eq!(saved.map(|(text, _)| unescape(text)), Some(def.description));
        assert!(!xml.contains("LogonTrigger"));
        assert!(xml.contains("<StartWhenAvailable>true</StartWhenAvailable>"));
        assert_eq!(xml.matches("<CalendarTrigger>").count(), 2);
        assert!(xml.contains("<StartBoundary>2027-01-01T04:30:00</StartBoundary>"));
        assert!(xml.contains("<StartBoundary>2026-12-31T16:30:00</StartBoundary>"));
        assert_eq!(windows_arg("a\"b\\"), r#""a\"b\\""#);
        Ok(())
    }

    #[test]
    fn scheduled_task() -> Result<()> {
        let mut def = definition();
        assert!(matches!(
            task(&def, "S-1-5-21", Trigger::Login, DateTime::MIN),
            Err(Error::Environment)
        ));
        def.environment.clear();
        let task = task(&def, "S-1-5-21", Trigger::Login, DateTime::MIN)?;
        assert!(task.contains("<Command>/a &amp; b/100%/maa</Command>"));
        assert!(task.contains(r#"<Arguments>"run" "a b"</Arguments>"#));
        assert_eq!(task.matches("<UserId>S-1-5-21</UserId>").count(), 2);
        Ok(())
    }
}
