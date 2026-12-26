//! `maa serve`, the process that lets other commands share devices.

use std::time::Duration;

use anyhow::{Context, Result};
use log::{error, warn};
use maa_daemon::{Daemon, Listener};
use maa_executor::Executor;
use tokio::select;

use crate::{context::AppContext, state::CLI_VERSION_STR, worker};

/// Serves other commands until the first interrupt, and then cancels all runs.
pub fn serve(app: &AppContext, idle_timeout: Duration) -> Result<()> {
    let state_dir = app.dirs().state();
    let executor = Executor {
        launcher: worker::launcher()?,
        state_dir: state_dir.to_owned(),
        agent: app.http()?.clone(),
    };
    worker::block_on(async {
        let listener = Listener::bind(state_dir).context("Failed to start the daemon")?;
        println!("The daemon is ready");
        let name = format!("maa-cli/{CLI_VERSION_STR}");
        let daemon = Daemon::new(executor, idle_timeout);
        maa_daemon::serve(daemon, listener, &name, async {
            if let Err(error) = interrupted().await {
                error!("Failed to wait for a signal: {error}");
            }
            warn!("Stopping, interrupt again to exit immediately");
            tokio::spawn(async {
                let _ = interrupted().await;
                std::process::exit(1);
            });
        })
        .await;
        Ok(())
    })?
}

/// Waits for Ctrl-C or another request to stop, without waking up in the meantime.
async fn interrupted() -> std::io::Result<()> {
    #[cfg(unix)]
    let mut stop = {
        use tokio::signal::unix::{SignalKind, signal};
        signal(SignalKind::terminate())?
    };
    #[cfg(windows)]
    let mut stop = tokio::signal::windows::ctrl_break()?;
    select! {
        result = tokio::signal::ctrl_c() => result,
        _ = stop.recv() => Ok(()),
    }
}
