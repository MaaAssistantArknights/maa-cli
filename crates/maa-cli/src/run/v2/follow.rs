//! The progress and the result of a run.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::{Result, bail};
use log::{error, info, warn};
use maa_core::Callback;
use maa_executor::{Error, Event, Events, Outcome, Phase, Run, RunStatus};
use tokio::{select, time::sleep};

use crate::run::{callback::MaaCallback, interrupt_flag};

/// A flag that the first Ctrl-C or termination signal sets. The next one ends the process.
pub struct Interrupt(Arc<AtomicBool>);

impl Interrupt {
    pub fn register() -> Result<Self> {
        Ok(Self(interrupt_flag()?))
    }

    /// Waits for the first signal.
    pub async fn wait(&self) {
        while !self.0.load(Ordering::Relaxed) {
            sleep(Duration::from_millis(100)).await;
        }
    }

    /// Lets the next signal end the process, even if it is the first one.
    pub fn exit_on_next_signal(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Returns the logger for the messages of MaaCore.
///
/// It never uses the HTTP client, because the executor sends the reports.
pub fn logger(http: &ureq::Agent) -> MaaCallback {
    let auto_reconnect = true;
    MaaCallback::new(http.clone(), auto_reconnect).0
}

/// Logs the progress of a run and cancels it on the first interrupt.
///
/// Returns the status at the end of the run.
pub async fn follow(
    run: &Run,
    mut events: Events,
    interrupt: &Interrupt,
    logger: &MaaCallback,
) -> Arc<RunStatus> {
    let mut cancelled = false;
    let mut session = None;
    loop {
        let event = select! {
            event = events.recv() => event,
            () = interrupt.wait(), if !cancelled => {
                cancelled = true;
                warn!("Stopping, interrupt again to exit immediately");
                run.cancel();
                continue;
            }
        };
        match event {
            Some(Event::Message { at, message }) => {
                if let Some(at) = at
                    && session.replace(at.session) != Some(at.session)
                    && let Some(name) = &run.status().sessions[at.session].name
                {
                    info!("Account {name}");
                }
                logger.on_message(message.kind, Some(message.details.get()));
            }
            Some(Event::Error(message)) => error!("{message}"),
            Some(Event::Phase(_) | Event::Task { .. }) => {}
            None => return run.status(),
        }
    }
}

/// Converts the status at the end of a run to the result of the command.
pub fn result(status: &RunStatus) -> Result<()> {
    match status.phase {
        Phase::Finished(Outcome::Succeeded) => Ok(()),
        Phase::Finished(Outcome::Failed) => bail!("Some error occurred during running task!"),
        Phase::Finished(Outcome::Cancelled) => bail!("Interrupted by user!"),
        _ => Err(Error::Interrupted.into()),
    }
}
