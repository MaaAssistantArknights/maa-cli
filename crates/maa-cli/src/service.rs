//! `maa service`, which lets the service manager of the system run `maa serve`.

use std::{
    env, thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use maa_dirs::MAA_CLI_EXE;
use maa_service::{Definition, Service};
use maa_str_ext::ToUtf8String;

use crate::{command::ServiceCommand, context::AppContext, daemon, worker};

pub fn run(cx: &AppContext, command: ServiceCommand) -> Result<()> {
    let service = Service::new("serve")?;
    let installed = service.installed()?;
    let running = || worker::block_on(running(cx));
    let stop = || -> Result<()> {
        service.stop().context("Failed to stop the service")?;
        if cfg!(windows) {
            wait(10, || Ok(!running()?)).context("Failed to stop the service")?;
        }
        Ok(())
    };
    match command {
        ServiceCommand::Install { idle_timeout } => {
            if installed {
                stop()?;
            }
            service.install(&definition(cx, idle_timeout)?)?;
        }
        ServiceCommand::Status => {
            let answer = |yes| if yes { "yes" } else { "no" };
            println!("Installed: {}", answer(installed));
            println!("Running: {}", answer(running()?));
            return Ok(());
        }
        _ if !installed => bail!("The service is not installed"),
        ServiceCommand::Uninstall => {
            stop()?;
            return Ok(service.uninstall()?);
        }
        ServiceCommand::Restart => stop()?,
    }

    if running()? {
        bail!("`maa serve` is already running, stop it and run `maa service restart`");
    }
    service.start()?;
    wait(30, running).context("`maa serve` did not start, run it to see the reason")
}

fn definition(cx: &AppContext, idle_timeout: Option<u64>) -> Result<Definition> {
    let program = program()?;
    let mut args = vec!["serve".to_owned()];
    if let Some(seconds) = idle_timeout {
        args.push(format!("--idle-timeout={seconds}"));
    }
    if cfg!(windows) {
        args.push("--no-console".to_owned());
    }
    if !cfg!(target_os = "linux") {
        let log = cx.dirs().log().join("serve.log").to_utf8_string()?;
        args.push(format!("--log-file={log}"));
    }
    Ok(Definition {
        program,
        args,
        environment: environment()?,
        stop_seconds: 120,
    })
}

/// Returns whether there is a daemon, which does not have to belong to the service.
pub async fn running(cx: &AppContext) -> bool {
    let client = maa_daemon::Client::connect(cx.dirs().state(), daemon::NAME).await;
    !matches!(client, Ok(None))
}

/// Closes the window that the Task Scheduler opens for `maa serve`.
pub fn close_console() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{
            FreeConsole, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
        };
        // SAFETY: These functions have no requirements.
        unsafe {
            FreeConsole();
            // Child processes cannot be started with the closed handles.
            for id in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
                SetStdHandle(id, std::ptr::null_mut());
            }
        }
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

/// Returns the variables to save for `maa serve`.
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
        || (name.starts_with("XDG_") && name.ends_with("_HOME"))
        || proxies.contains(&name.to_ascii_uppercase().as_str())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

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
