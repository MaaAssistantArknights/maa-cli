//! Commands run by the system at login or at fixed times.

use std::{
    env,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use clap::Parser;
use maa_dirs::MAA_CLI_EXE;
use maa_service::{Definition, Service};
use maa_str_ext::ToUtf8String;

use crate::{
    command::{Cli, ScheduleCommand, ServiceCommand},
    context::AppContext,
    daemon,
    run::task_file,
    worker,
};

pub fn run(cx: &AppContext, command: ServiceCommand) -> Result<()> {
    let service = Service::new("daemon")?;
    let installed = service.installed()?;
    let running = || worker::block_on(running(cx));
    let stop = || -> Result<()> {
        service.stop().context("Failed to stop the service")?;
        wait(10, || Ok(!running()?)).context(
            "The daemon is still running. If you started it in a terminal, stop it there with Ctrl-C",
        )
    };
    match command {
        ServiceCommand::Install { idle_timeout } => {
            let mut args = vec![
                "daemon".to_owned(),
                "serve".to_owned(),
                "--managed".to_owned(),
            ];
            if let Some(seconds) = idle_timeout {
                args.push(format!("--idle-timeout={seconds}"));
            }
            let definition = definition(cx, "daemon", args)?;
            if installed {
                stop()?;
            }
            service.install(&definition)?;
            if running()? {
                bail!("A daemon is already running. Stop it and run `maa daemon start`");
            }
        }
        ServiceCommand::Status => {
            let answer = |yes| if yes { "yes" } else { "no" };
            println!("Installed: {}", answer(installed));
            println!("Running: {}", answer(running()?));
            return Ok(());
        }
        _ if !installed => bail!("The service is not installed. Run `maa daemon install` first"),
        ServiceCommand::Uninstall => {
            stop()?;
            return Ok(service.uninstall()?);
        }
        ServiceCommand::Start => {
            if running()? {
                return Ok(());
            }
        }
        ServiceCommand::Stop => return stop(),
        ServiceCommand::Restart => stop()?,
    }

    service.start()?;
    wait(30, running).context("The daemon did not start. Run `maa daemon serve` to see why")
}

/// Starts the service after the daemon has exited to restart, which Task Scheduler does not do on
/// its own.
#[cfg(windows)]
pub fn start_again() -> Result<()> {
    let service = Service::new("daemon")?;
    wait(30, || Ok(service.ready()?))?;
    Ok(service.start()?)
}

pub fn schedule(cx: &AppContext, command: ScheduleCommand) -> Result<()> {
    match command {
        ScheduleCommand::Add {
            task,
            name,
            mut at,
            args,
        } => {
            let name = name.unwrap_or_else(|| task.clone());
            check_name(&name)?;
            let definition = scheduled_run(cx, &name, task, args)?;
            at.sort_unstable();
            at.dedup();
            maa_service::schedule(&name, definition, &at)?;
        }
        ScheduleCommand::Remove { name } => {
            check_name(&name)?;
            maa_service::unschedule(&name)?;
        }
        ScheduleCommand::List => {
            for schedule in maa_service::schedules()? {
                println!("{schedule}");
            }
        }
    }
    Ok(())
}

fn check_name(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
        "Invalid schedule name {name:?}. Use --name with ASCII letters, digits, '-' or '_'"
    );
    Ok(())
}

fn scheduled_run(
    cx: &AppContext,
    name: &str,
    task: String,
    args: Vec<String>,
) -> Result<Definition> {
    let file = task_file(cx, task.as_ref());
    ensure!(file.is_file(), "Task file not found: {}", file.display());
    let mut command = vec!["run".to_owned(), task, "--batch".to_owned()];
    command.extend(args);
    let definition = definition(cx, &format!("schedule-{name}"), command)?;
    Cli::try_parse_from(std::iter::once(&definition.program).chain(&definition.args))?;
    Ok(definition)
}

fn definition(cx: &AppContext, name: &str, mut args: Vec<String>) -> Result<Definition> {
    let description = format!("maa {}", args.join(" "));
    let log = cx
        .dirs()
        .log()
        .join(format!("{name}.log"))
        .to_utf8_string()?;
    if cfg!(windows) {
        args.push(format!("--console-log={log}"));
    }
    Ok(Definition {
        description,
        program: program()?.to_utf8_string()?,
        args,
        log,
        environment: environment()?,
        stop_seconds: 120,
    })
}

/// Returns whether there is a daemon, which does not have to belong to the service.
async fn running(cx: &AppContext) -> bool {
    let client = maa_daemon::Client::connect(cx.dirs().state(), daemon::NAME).await;
    !matches!(client, Ok(None))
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

/// Returns the path of this program that stays the same when a package manager updates it.
pub fn program() -> Result<PathBuf> {
    let exe = env::current_exe()?;
    let target = dunce::canonicalize(&exe)?;
    let path = env::var_os("PATH").unwrap_or_default();
    let stable = env::split_paths(&path)
        .map(|dir| dir.join(MAA_CLI_EXE))
        .find(|path| path.is_absolute() && dunce::canonicalize(path).is_ok_and(|p| p == target));
    Ok(stable.unwrap_or(exe))
}

/// Returns the variables to save with the command.
fn environment() -> Result<Vec<(String, String)>> {
    let mut vars = Vec::new();
    if cfg!(windows) {
        return Ok(vars);
    }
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
        || (name.starts_with("XDG_") || name.starts_with("ANDROID_")) && name.ends_with("_HOME")
        || proxies.contains(&name.to_ascii_uppercase().as_str())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn schedule_arguments() -> Result<()> {
        use crate::command::Command;
        let add = ["maa", "schedule", "add", "日常"];
        for time in ["24:00", "03:60", "12:00:00", "*:00"] {
            assert!(Cli::try_parse_from(add.into_iter().chain(["--at", time])).is_err());
        }
        assert!(Cli::try_parse_from(add).is_err());
        let cli = Cli::try_parse_from(add.into_iter().chain([
            "--at", "04:30", "--at", "16:30", "--name", "a-1_b", "--", "-p", "other",
        ]))?;
        let Command::Schedule(ScheduleCommand::Add {
            task,
            at,
            name,
            args,
        }) = cli.command
        else {
            bail!("expected schedule add");
        };
        assert!(check_name(&task).is_err());
        assert!(check_name("../daily").is_err());
        check_name(&name.context("missing name")?)?;
        assert_eq!(at.len(), 2);
        assert_eq!(args, ["-p", "other"]);
        Ok(())
    }

    #[test]
    fn schedule_checks_the_run_before_registration() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let cx = AppContext::for_test_at(tmp.path());
        let file = cx.dirs().config().join("tasks/日常.yaml");
        std::fs::create_dir_all(cx.dirs().config().join("tasks"))?;
        let run = |task: &str, args: &[&str]| {
            scheduled_run(
                &cx,
                "noon",
                task.into(),
                args.iter().map(|s| s.to_string()).collect(),
            )
        };
        assert!(run("日常", &[]).is_err());
        std::fs::write(&file, "version: 2")?;
        assert!(run("日常", &["-S", "missing-value"]).is_err());
        assert!(run("日常", &["--bad-option"]).is_err());
        let def = run("日常", &["-p", "other"])?;
        assert_eq!(def.description, "maa run 日常 --batch -p other");
        assert!(
            def.args
                .starts_with(&["run", "日常", "--batch", "-p", "other"].map(String::from))
        );
        let absolute = file.to_utf8_string()?;
        assert_eq!(run(&absolute, &[])?.args[1], absolute);
        Ok(())
    }

    #[test]
    fn needed_variables() {
        for name in [
            "PATH",
            "MAA_CONFIG_DIR",
            "XDG_STATE_HOME",
            "ANDROID_HOME",
            "ANDROID_AVD_HOME",
            "https_proxy",
            "NO_PROXY",
        ] {
            assert!(is_needed(name), "{name}");
        }
        for name in ["HOME", "XDG_RUNTIME_DIR", "ANDROID_SERIAL", "SSH_AUTH_SOCK"] {
            assert!(!is_needed(name), "{name}");
        }
    }
}
