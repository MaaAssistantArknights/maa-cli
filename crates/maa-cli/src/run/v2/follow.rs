//! The progress and the result of a run.

use std::{
    path::Path,
    pin::pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, Result, bail};
use log::{error, info, warn};
use maa_daemon::{Daemon, Notification, RemoteRun, RunInfo, Submission, SubmittedRun, Waiting};
use maa_executor::{Error, Outcome, Phase, RunStatus, TaskState, TaskStatus};
use tokio::{select, time::sleep};

use super::{super::interrupt_flag, messages};
use crate::{context::AppContext, daemon};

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
}

/// A run in the daemon or in this process.
pub enum ActiveRun {
    Remote(RemoteRun),
    /// The daemon only exists for this run, so that it behaves in the same way.
    Local(SubmittedRun, Daemon),
}

impl ActiveRun {
    /// Submits a run to the daemon, or starts it in this process if there is no daemon.
    pub async fn submit(app: &AppContext, submission: Submission) -> Result<Self> {
        if let Some(run) =
            daemon::execute(app, async |client| client.submit(&submission).await).await?
        {
            return Ok(Self::Remote(run));
        }
        if submission.detached {
            bail!("`--detach` requires a running daemon");
        }
        let daemon = Daemon::new(daemon::executor(app)?, Duration::ZERO);
        let run = daemon.submit(daemon::NAME, submission).await?;
        Ok(Self::Local(run, daemon))
    }

    /// Returns the state of the run when it was submitted or subscribed to.
    pub fn info(&self) -> &Arc<RunInfo> {
        match self {
            Self::Remote(run) => &run.info,
            Self::Local(run, _) => &run.info,
        }
    }

    /// Logs the progress until the run has ended, and cancels it once `interrupted` is ready.
    ///
    /// Returns the final state.
    pub async fn follow(mut self, interrupted: impl Future<Output = ()>) -> Result<Arc<RunInfo>> {
        let mut interrupted = pin!(interrupted);
        let mut cancelled = false;
        let mut progress = Progress::default();
        let mut run = self.info().clone();
        progress.update(&run);
        while !run.finished {
            let notification = select! {
                notification = self.recv() => notification?,
                () = &mut interrupted, if !cancelled => {
                    cancelled = true;
                    warn!("Stopping, interrupt again to exit immediately");
                    self.cancel().await?;
                    continue;
                }
            };
            match notification {
                Some(Notification::Updated(info)) => {
                    run = info;
                    progress.update(&run);
                }
                Some(Notification::Message(message)) => {
                    if let Some(at) = message.at {
                        progress.enter_session(&run, at.session);
                    }
                    messages::log(&message.message);
                }
                Some(Notification::Lagged(count)) => warn!("{count} messages are missing"),
                None => return Err(Error::Interrupted.into()),
            }
        }
        Ok(run)
    }

    async fn recv(&mut self) -> Result<Option<Notification>> {
        match self {
            Self::Remote(run) => run
                .recv()
                .await
                .context("Lost the connection to the daemon, the result is unknown"),
            Self::Local(run, _) => Ok(run.notifications.recv().await),
        }
    }

    async fn cancel(&mut self) -> Result<()> {
        match self {
            Self::Remote(run) => run.cancel().await?,
            Self::Local(run, daemon) => daemon.cancel(run.info.id)?,
        }
        Ok(())
    }
}

/// What has already been logged.
#[derive(Default)]
struct Progress {
    waiting: Option<Waiting>,
    session: Option<usize>,
    errors: usize,
}

impl Progress {
    fn update(&mut self, run: &RunInfo) {
        if self.waiting != run.waiting {
            self.waiting = run.waiting;
            match run.waiting {
                Some(Waiting::Runs) => warn!("Waiting for other runs on this device"),
                Some(Waiting::Program) => warn!("Waiting for another program to close the device"),
                None => {}
            }
        }
        for error in &run.status.errors[self.errors..] {
            error!("{error}");
        }
        self.errors = run.status.errors.len();
    }

    fn enter_session(&mut self, run: &RunInfo, session: usize) {
        if self.session.replace(session) != Some(session)
            && let Some(name) = &run.status.sessions[session].name
        {
            info!("Account {name}");
        }
    }
}

/// Converts the status at the end of a run to the result of the command.
pub fn result(status: &RunStatus, device_dir: &Path) -> Result<()> {
    match status.phase {
        Phase::Finished(Outcome::Succeeded) => Ok(()),
        Phase::Finished(Outcome::Failed) => {
            let tasks: Vec<_> = status
                .sessions
                .iter()
                .flat_map(|session| &session.tasks)
                .filter(|task| task.state == TaskState::Failed)
                .map(TaskStatus::display_name)
                .collect();
            if tasks.is_empty() {
                let log = device_dir.join("debug").join("asst.log");
                bail!("The run failed, see {}", log.display());
            }
            bail!("Failed tasks: {}", tasks.join(", "))
        }
        Phase::Finished(Outcome::Cancelled) => bail!("Interrupted by user!"),
        _ => Err(Error::Interrupted.into()),
    }
}
