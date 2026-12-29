//! The progress and the result of a run.

use std::{
    pin::pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, Result, bail};
use jiff::tz::TimeZone;
use log::{error, info, warn};
use maa_daemon::{Daemon, Notification, RemoteRun, Submission, SubmittedRun};
use maa_executor::Error;
use maa_run_types::{
    Outcome, Phase, RunError, RunEvent, RunInfo, RunStatus, TaskDetail, TaskState, Waiting,
};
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
        if let Some(client) = daemon::connect(app).await? {
            return Ok(Self::Remote(client.submit(&submission).await?));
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
        while !run.status.phase.is_finished() {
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
                Some(Notification::Message(message)) => progress.log(&run, &message.event),
                Some(Notification::Lagged(count)) => warn!("{count} messages are missing"),
                None => return Err(Error::Interrupted.into()),
            }
        }
        if log::log_enabled!(log::Level::Debug) {
            progress.log_rosters(&run);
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
            error!("{}", describe_error(&run.status, error));
        }
        self.errors = run.status.errors.len();
    }

    fn log(&mut self, run: &RunInfo, event: &RunEvent) {
        match event {
            RunEvent::Task { at, state, .. } => {
                self.enter_session(run, at.session);
                let task = run.status.sessions[at.session].tasks[at.task].display_name();
                match state {
                    TaskState::Running => info!("{task} Start"),
                    TaskState::Succeeded => info!("{task} Completed"),
                    TaskState::Stopped => warn!("{task} Stopped"),
                    TaskState::Skipped => info!("{task} Skipped"),
                    // Failures are reported once from the snapshot, even after a lag.
                    TaskState::Pending | TaskState::Failed | TaskState::Unknown => {}
                }
            }
            RunEvent::LoggedInAgain { session } => {
                self.enter_session(run, *session);
                info!("Logged in again");
            }
            RunEvent::Message { at, message } => {
                if let Some(at) = at {
                    self.enter_session(run, at.session);
                }
                messages::log(message);
            }
            RunEvent::Phase(Phase::Finishing) => info!("Finishing run"),
            RunEvent::Phase(_) | RunEvent::Error(_) => {}
        }
    }

    fn enter_session(&mut self, run: &RunInfo, session: usize) {
        if self.session.replace(session) != Some(session)
            && let Some(name) = &run.status.sessions[session].name
        {
            info!("Account {name}");
        }
    }

    // Log the last scan once, even when subscribing after the run ended.
    fn log_rosters(&mut self, run: &RunInfo) {
        for (index, session) in run.status.sessions.iter().enumerate() {
            for task in &session.tasks {
                if let TaskDetail::OperBox(scan) = &task.detail
                    && *scan != Default::default()
                    && let Ok(json) = serde_json::to_string_pretty(scan)
                {
                    self.enter_session(run, index);
                    log::debug!("{}: {json}", task.display_name());
                }
            }
        }
    }
}

/// Includes the original time and position even when subscribing after the run has ended.
fn describe_error(status: &RunStatus, error: &RunError) -> String {
    let time = error.time.to_zoned_datetime(TimeZone::system());
    let time = time.strftime("%H:%M:%S");
    let message = &error.message;
    let Some(at) = error.at else {
        return format!("{time} {message}");
    };
    let session = &status.sessions[at.session];
    let task = &session.tasks[at.task];
    let account = match &session.name {
        Some(name) => format!("Account {name}"),
        None => format!("Session {}", at.session + 1),
    };
    let name = task.display_name();
    format!("{time} {account}, task {} ({name}): {message}", at.task + 1)
}

/// Converts the status at the end of a run to the result of the command.
pub fn result(status: &RunStatus) -> Result<()> {
    match status.phase {
        Phase::Finished(Outcome::Succeeded) => Ok(()),
        Phase::Finished(Outcome::Failed) => bail!("Run failed"),
        Phase::Finished(Outcome::Cancelled) => bail!("Interrupted by user!"),
        _ => Err(Error::Interrupted.into()),
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_run_types::{SessionStatus, TaskPosition, TaskStatus, TaskType};

    use super::*;

    #[test]
    fn failure_identifies_the_account_and_task_even_after_the_run() {
        let session = |name: &str| SessionStatus {
            name: Some(name.into()),
            relogins: 0,
            tasks: vec![TaskStatus::new(None, TaskType::Fight); 2],
        };
        let status = RunStatus {
            phase: Phase::Finished(Outcome::Failed),
            sessions: vec![session("main"), session("alt")],
            errors: vec![RunError::new(
                Some(TaskPosition {
                    session: 1,
                    task: 1,
                }),
                "login failed",
            )],
        };
        let error = describe_error(&status, &status.errors[0]);
        assert!(
            error.contains("Account alt, task 2 (Fight): login failed"),
            "{error}"
        );
    }
}
