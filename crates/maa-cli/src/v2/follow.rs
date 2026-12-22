//! Waits for a run and shows its progress.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::RecvTimeoutError,
    },
    thread,
    time::Duration,
};

use anyhow::{Context, Result, bail};
use log::{error, info, warn};
use maa_daemon::{Daemon, EventBody, Outcome, RequestError, RunId, RunPlan, RunState, TaskState};
use signal_hook::consts::TERM_SIGNALS;

use super::summary::Summary;
use crate::{
    App,
    run::{CommonArgs, callback::MaaCallback},
};

const POLL: Duration = Duration::from_millis(100);

/// Set by the first Ctrl-C or termination signal. The second one ends the process at once.
pub(super) struct Interrupted(Arc<AtomicBool>);

impl Interrupted {
    pub fn register() -> Result<Self> {
        let flag = Arc::new(AtomicBool::new(false));
        for signal in TERM_SIGNALS {
            signal_hook::flag::register_conditional_default(*signal, Arc::clone(&flag))
                .and_then(|_| signal_hook::flag::register(*signal, Arc::clone(&flag)))
                .context("Failed to register signal handler!")?;
        }
        Ok(Self(flag))
    }

    fn get(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// Make a request that takes some time, and shut down the daemon if interrupted meanwhile.
    pub fn call(
        &self,
        daemon: &Daemon,
        request: impl FnOnce() -> Result<(), RequestError> + Send,
    ) -> Result<()> {
        let result = thread::scope(|scope| {
            let request = scope.spawn(request);
            while !request.is_finished() {
                if self.get() {
                    daemon.shut_down();
                }
                thread::sleep(POLL);
            }
            request.join()
        });
        if self.get() {
            bail!("Interrupted by user!");
        }
        match result {
            Ok(result) => Ok(result?),
            Err(panic) => std::panic::resume_unwind(panic),
        }
    }
}

impl Drop for Interrupted {
    fn drop(&mut self) {
        // The handlers stay registered. Let the next signal end the process.
        self.0.store(true, Ordering::Relaxed);
    }
}

impl App {
    pub(super) fn follow(
        &self,
        daemon: &Daemon,
        run: RunId,
        plan: &RunPlan,
        interrupted: &Interrupted,
        args: &CommonArgs,
    ) -> Result<()> {
        let callback = MaaCallback::for_logging(self.http()?.clone());
        let mut cancelled = false;
        let mut current_session = None;
        let (mut status, mut events) = daemon.subscribe(run)?;
        while !status.state.is_finished() {
            if interrupted.get() && !cancelled {
                cancelled = true;
                warn!("Stopping, interrupt again to exit immediately");
                daemon.cancel(run)?;
            }
            let event = match events.recv_timeout(POLL) {
                Ok(event) => event,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    // The run has finished, or this process was too slow to print the events.
                    (status, events) = daemon.subscribe(run)?;
                    continue;
                }
            };
            let session = match &event.body {
                EventBody::Core {
                    position: Some(position),
                    ..
                }
                | EventBody::Task {
                    position,
                    state: TaskState::Running,
                } => position.session(),
                _ => None,
            };
            if let Some(session) = session
                && current_session != Some(session)
            {
                current_session = Some(session);
                if let Some(name) = &plan.sessions[session].name {
                    info!("Account {name}");
                }
            }
            match event.body {
                EventBody::Core { kind, details, .. } => callback.log(kind, details),
                EventBody::Error(message) => error!("{message}"),
                _ => {}
            }
        }

        if !args.no_summary {
            print!("{}", Summary::new(plan, &status));
        }
        match status.state {
            RunState::Finished(Outcome::Succeeded) => Ok(()),
            RunState::Finished(Outcome::Cancelled) => bail!("Interrupted by user!"),
            RunState::Finished(Outcome::Unknown) => {
                bail!("The result of some tasks is unknown!")
            }
            _ => bail!("Some error occurred during running task!"),
        }
    }
}
