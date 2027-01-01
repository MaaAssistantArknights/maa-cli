//! Cooperative shutdown for asynchronous commands.

use log::{error, warn};

/// The first signal asks the command to stop. A second one interrupts cleanup.
pub async fn interrupted() {
    if let Err(error) = wait().await {
        error!("Failed to wait for a signal: {error}");
        return std::future::pending().await;
    }
    warn!("Stopping, interrupt again to exit immediately");
    tokio::spawn(async {
        if wait().await.is_ok() {
            std::process::exit(1);
        }
    });
}

#[cfg(unix)]
async fn wait() -> std::io::Result<()> {
    use tokio::signal::unix::{SignalKind, signal};

    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let mut quit = signal(SignalKind::quit())?;
    tokio::select! {
        _ = interrupt.recv() => (),
        _ = terminate.recv() => (),
        _ = quit.recv() => (),
    }
    Ok(())
}

#[cfg(windows)]
async fn wait() -> std::io::Result<()> {
    let mut stop = tokio::signal::windows::ctrl_break()?;
    tokio::select! {
        result = tokio::signal::ctrl_c() => result,
        _ = stop.recv() => Ok(()),
    }
}
