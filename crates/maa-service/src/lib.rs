#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Services run at login by launchd, systemd or Task Scheduler for the current user.

use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Output},
    thread,
    time::{Duration, Instant},
};

use Manager::*;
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

/// A command to run at login.
pub struct Definition {
    /// The absolute path of the executable.
    pub program: String,
    /// The arguments, excluding the program itself.
    pub args: Vec<String>,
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
        let (name, manager) = match env::consts::OS {
            "macos" => {
                let dir = expand_tilde(Path::new("~/Library/LaunchAgents"));
                let label = format!("com.loong.maa.{name}");
                let domain = format!("gui/{}", checked("id", &["-u"])?);
                let plist = dir.join(format!("{label}.plist"));
                (label, Launchd { domain, plist })
            }
            "linux" => {
                let config = env::var_os("XDG_CONFIG_HOME").unwrap_or("~/.config".into());
                let name = format!("maa-{name}.service");
                let unit = expand_tilde(Path::new(&config)).join(format!("systemd/user/{name}"));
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
        let name = &self.name;
        match &self.manager {
            Launchd { plist, .. } => write(plist, &agent(definition, name))?,
            Systemd { unit } => {
                let session = "graphical-session.target";
                let state = ["--user", "show", "--property=ActiveState", session];
                let graphical = checked("systemctl", &state)? == "ActiveState=active";
                let target = if graphical { session } else { "default.target" };
                write(unit, &unit_file(definition, target))?;
                // Unlike `enable`, this removes the link of the previous target.
                checked("systemctl", &["--user", "reenable", name])?;
            }
            TaskScheduler { sid } => {
                // schtasks /Create requires UTF-16 with a byte order mark.
                let xml = format!("\u{feff}{}", task(definition, sid)?);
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
                fs::remove_file(unit)?;
                checked("systemctl", &["--user", "daemon-reload"])?;
            }
            TaskScheduler { .. } => {
                checked("schtasks", &["/Delete", "/TN", &self.name, "/F"])?;
            }
        }
        Ok(())
    }

    /// Asks the service manager to start the program without waiting for it to be ready.
    pub fn start(&self) -> Result<()> {
        match &self.manager {
            Launchd { domain, plist } => {
                let path = plist.as_path().to_utf8_string()?;
                checked("launchctl", &["bootstrap", domain, &path])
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
            }
            TaskScheduler { .. } => {
                checked("schtasks", &["/End", "/TN", &self.name])?;
            }
        }
        Ok(())
    }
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

fn write(path: &Path, definition: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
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

fn unit_file(definition: &Definition, target: &str) -> String {
    let quote = |value: &str| {
        let value = value.replace('\\', r"\\").replace('"', "\\\"");
        format!("\"{}\"", value.replace('%', "%%"))
    };
    let command: Vec<_> = definition.command().map(|arg| quote(arg)).collect();
    let command = command.join(" ");
    let environment: String = definition
        .environment
        .iter()
        .map(|(name, value)| format!("Environment={}\n", quote(&format!("{name}={value}"))))
        .collect();
    let seconds = definition.stop_seconds;
    format!(
        "[Unit]
Description=maa-cli
PartOf={target}
After={target}

[Service]
ExecStart={command}
{environment}KillMode=mixed
TimeoutStopSec={seconds}

[Install]
WantedBy={target}
"
    )
}

fn agent(definition: &Definition, label: &str) -> String {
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
    // Other process types limit the CPU usage.
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
<key>Label</key><string>{label}</string>
<key>ProgramArguments</key>
<array>
{command}</array>
<key>EnvironmentVariables</key>
<dict>
{environment}</dict>
<key>RunAtLoad</key><true/>
<key>ProcessType</key><string>Interactive</string>
<key>ExitTimeOut</key><integer>{seconds}</integer>
</dict>
</plist>
"#
    )
}

fn task(definition: &Definition, sid: &str) -> Result<String> {
    if !definition.environment.is_empty() {
        return Err(Error::Environment);
    }
    let program = escape(&definition.program);
    let arguments: Vec<_> = definition
        .args
        .iter()
        .map(|arg| format!("\"{arg}\""))
        .collect();
    let arguments = escape(&arguments.join(" "));
    // By default, a task has a low priority, does not start on battery and ends after three days.
    Ok(format!(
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
    ))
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

    fn definition() -> Definition {
        Definition {
            program: "/a & b/100%/maa".into(),
            args: vec!["run".into(), "a b".into()],
            environment: vec![("PATH".into(), r#"/a & b:\"100%""#.into())],
            stop_seconds: 120,
        }
    }

    #[test]
    fn systemd_unit() {
        let unit = unit_file(&definition(), "default.target");
        assert!(unit.contains(r#"ExecStart="/a & b/100%%/maa" "run" "a b""#));
        assert!(unit.contains(r#"Environment="PATH=/a & b:\\\"100%%\"""#));
        assert!(unit.contains("TimeoutStopSec=120\n"));
        assert!(unit.ends_with("WantedBy=default.target\n"));
    }

    #[test]
    fn launch_agent() {
        let mut def = definition();
        let plist = agent(&def, "com.loong.maa.test");
        assert!(plist.contains("<key>Label</key><string>com.loong.maa.test</string>"));
        assert!(plist.contains("<string>/a &amp; b/100%/maa</string>\n<string>run</string>"));
        assert!(plist.contains(r#"<key>PATH</key><string>/a &amp; b:\"100%"</string>"#));
        assert!(plist.contains("<key>ExitTimeOut</key><integer>60</integer>"));
        def.stop_seconds = 15;
        assert!(agent(&def, "test").contains("<key>ExitTimeOut</key><integer>15</integer>"));
    }

    #[test]
    fn scheduled_task() -> Result<()> {
        let mut def = definition();
        assert!(matches!(task(&def, "S-1-5-21"), Err(Error::Environment)));
        def.environment.clear();
        let task = task(&def, "S-1-5-21")?;
        assert!(task.contains("<Command>/a &amp; b/100%/maa</Command>"));
        assert!(task.contains(r#"<Arguments>"run" "a b"</Arguments>"#));
        assert_eq!(task.matches("<UserId>S-1-5-21</UserId>").count(), 2);
        Ok(())
    }
}
