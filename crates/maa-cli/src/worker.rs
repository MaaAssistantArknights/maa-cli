//! The processes that MaaCore is loaded in.

use anyhow::{Context, Result};
use maa_worker::Launcher;

/// The argument for running `maa` as such a process.
pub const WORKER: &str = "worker";

/// Creates a launcher for the processes.
pub fn launcher() -> Result<Launcher> {
    let program = crate::service::program().context("Failed to find the program of maa")?;
    Ok(Launcher::new(program, [WORKER]))
}

/// Runs a future that controls such a process on the current thread.
pub fn block_on<T>(future: impl Future<Output = T>) -> Result<T> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("Failed to start the async runtime")?;
    Ok(runtime.block_on(future))
}
