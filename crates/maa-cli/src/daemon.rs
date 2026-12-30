//! The daemon that lets commands share devices, and the commands that manage its runs.

use std::{sync::Once, time::Duration};

use anyhow::{Context, Result, bail};
use jiff::{Timestamp, tz::TimeZone};
use log::{error, warn};
use maa_daemon::{Client, ClientError, Daemon, Listener};
use maa_executor::Executor;
use maa_run_types::{CurrentTask, Outcome, Phase, RunId, RunSummary, Waiting};
use prettytable::{Table, format, row};
use tokio::select;

use crate::{
    context::AppContext,
    run::{ActiveRun, Summary},
    worker,
};

/// The name and version of this program for the other side of a connection.
pub const NAME: &str = concat!("maa-cli/", env!("MAA_VERSION"));

/// Creates the executor that opens devices.
pub fn executor(app: &AppContext) -> Result<Executor> {
    Ok(Executor {
        launcher: worker::launcher()?,
        state_dir: app.dirs().state().to_owned(),
        agent: app.http()?.clone(),
    })
}

/// Serves other commands until interrupted.
pub fn serve(app: &AppContext, idle_timeout: Duration) -> Result<()> {
    let daemon = Daemon::new(executor(app)?, idle_timeout);
    worker::block_on(async {
        let listener = Listener::bind(app.dirs().state()).context("Failed to start the daemon")?;
        println!("The daemon is ready");
        maa_daemon::serve(daemon, listener, NAME, async {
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

const RESTART: &str = "After all runs finish, run `maa daemon restart` for the service or restart `maa daemon serve` manually.";

/// Only the absence of a daemon allows a command to run locally.
pub async fn connect(app: &AppContext) -> Result<Option<Client>> {
    match handshake(app).await {
        Ok(client) => Ok(client),
        Err(error @ ClientError::ProtocolMismatch { .. }) => bail!("{error}. {RESTART}"),
        Err(error) => Err(error).context("Failed to connect to the daemon"),
    }
}

/// Warns if a daemon of another version is running.
///
/// The short timeout keeps a stuck daemon from delaying commands that do not need it.
pub fn check_version(app: &AppContext) {
    let _ = worker::block_on(async {
        if let Ok(Err(error @ ClientError::ProtocolMismatch { .. })) =
            tokio::time::timeout(Duration::from_millis(250), handshake(app)).await
        {
            warn!("{error}. {RESTART}");
        }
    });
}

async fn handshake(app: &AppContext) -> Result<Option<Client>, ClientError> {
    let client = Client::connect(app.dirs().state(), NAME).await?;
    if let Some(client) = &client
        && client.server() != NAME
    {
        static WARNING: Once = Once::new();
        WARNING.call_once(|| {
            warn!(
                "Using daemon {} with client {NAME}. {RESTART}",
                client.server()
            );
        });
    }
    Ok(client)
}

async fn require_daemon(app: &AppContext) -> Result<Client> {
    connect(app)
        .await?
        .context("There is no daemon, start it with `maa daemon serve`")
}

/// Lists all runs.
pub fn ps(app: &AppContext) -> Result<()> {
    worker::block_on(async {
        let mut client = require_daemon(app).await?;
        let runs = client.runs().await?;
        print!("{}", runs_table(&runs, &TimeZone::system()));
        Ok(())
    })?
}

/// Shows the progress of a run until it ends, and then its results.
///
/// Without an ID, this is the only run that has not ended.
pub fn watch(app: &AppContext, id: Option<RunId>) -> Result<()> {
    worker::block_on(async {
        let mut client = require_daemon(app).await?;
        let id = match id {
            Some(id) => id,
            None => {
                let runs = client.runs().await?;
                active_run(&runs)?.context("There is no active run")?.id
            }
        };
        let run = client.subscribe(id).await?;
        if !run.info.status.phase.is_finished() {
            println!("{}", describe(&run.info.summary()));
            if matches!(run.info.status.phase, Phase::Running | Phase::Finishing)
                && !run.info.status.sessions.is_empty()
            {
                print!("{}", Summary::new(&run.info.status));
            }
        }
        // The run goes on if this is interrupted.
        let run = ActiveRun::Remote(run);
        let info = run.follow(std::future::pending()).await?;
        println!("{}", describe(&info.summary()));
        if !info.status.sessions.is_empty() {
            print!("{}", Summary::new(&info.status));
        }
        Ok(())
    })?
}

/// Requests runs to stop.
///
/// Without an ID, this is the only run that has not ended.
pub fn cancel(app: &AppContext, ids: Vec<RunId>) -> Result<()> {
    worker::block_on(async {
        let mut client = require_daemon(app).await?;
        let runs = client.runs().await?;
        let runs = runs_to_cancel(&runs, ids)?;
        if runs.is_empty() {
            println!("There is no active run");
        }
        for RunSummary { id, name, .. } in runs {
            client.cancel(*id).await?;
            println!("Cancelling run {id} ({name})");
        }
        Ok(())
    })?
}

/// Returns the runs that have to be cancelled, in this order.
fn runs_to_cancel(runs: &[RunSummary], mut ids: Vec<RunId>) -> Result<Vec<&RunSummary>> {
    if ids.is_empty() {
        return Ok(active_run(runs)?.into_iter().collect());
    }
    // Cancelling the waiting runs first prevents them from starting in the meantime.
    ids.sort_unstable_by(|a, b| b.cmp(a));
    ids.dedup();
    let find = |id| {
        let run = runs.iter().find(|run| run.id == id);
        run.with_context(|| format!("There is no run {id}"))
    };
    let mut found = ids.into_iter().map(find).collect::<Result<Vec<_>>>()?;
    found.retain(|run| !run.phase.is_finished());
    Ok(found)
}

/// Returns the only run that has not ended, if there is one.
fn active_run(runs: &[RunSummary]) -> Result<Option<&RunSummary>> {
    let active: Vec<_> = runs.iter().filter(|run| !run.phase.is_finished()).collect();
    if active.len() > 1 {
        let active: Vec<_> = active
            .iter()
            .map(|RunSummary { id, name, .. }| format!("{id} ({name})"))
            .collect();
        bail!(
            "There are several active runs, add an ID: {}",
            active.join(", ")
        );
    }
    Ok(active.first().copied())
}

fn runs_table(runs: &[RunSummary], timezone: &TimeZone) -> Table {
    let mut table = Table::new();
    table.set_format(*format::consts::FORMAT_NO_LINESEP_WITH_TITLE);
    table.set_titles(row!["ID", "RUN", "DEVICE", "SUBMITTED", "STATE"]);
    let time = |time: Timestamp| time.to_zoned_datetime(timezone.clone());
    for run in runs {
        let submitted_at = time(run.submitted_at).strftime("%m-%d %H:%M");
        table.add_row(row![run.id, run.name, run.device, submitted_at, state(run)]);
    }
    table
}

fn describe(run: &RunSummary) -> String {
    let RunSummary {
        id, name, device, ..
    } = run;
    format!("Run {id} ({name}) on {device}: {}", state(run))
}

fn state(run: &RunSummary) -> String {
    let state = match (run.waiting, run.phase) {
        (Some(Waiting::Program), _) => "Waiting for another program",
        (Some(Waiting::Runs), _) | (None, Phase::Waiting) => "Waiting",
        (None, Phase::Preparing) => "Preparing",
        (None, Phase::Running) => {
            if let Some(CurrentTask { name, index, total }) = &run.task {
                return format!("Running: {name} ({index}/{total})");
            }
            "Running"
        }
        (None, Phase::Finishing) => "Finishing",
        (None, Phase::Finished(Outcome::Succeeded)) => "Succeeded",
        (None, Phase::Finished(Outcome::Failed)) => "Failed",
        (None, Phase::Finished(Outcome::Cancelled)) => "Cancelled",
    };
    state.to_owned()
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn run(id: RunId, name: &str, phase: Phase) -> RunSummary {
        RunSummary {
            id,
            name: name.to_owned(),
            device: "waydroid".to_owned(),
            submitted_at: "2026-12-21T10:00:59Z".parse().unwrap(),
            waiting: None,
            phase,
            task: None,
        }
    }

    #[test]
    fn choice_of_runs() {
        let runs = [
            run(1, "fight", Phase::Finished(Outcome::Succeeded)),
            run(2, "run daily", Phase::Running),
            run(3, "run weekly", Phase::Waiting),
        ];
        let find = |count, ids: &[_]| {
            let found = runs_to_cancel(&runs[..count], ids.to_vec());
            let found = found.map_err(|error| error.to_string());
            found.map(|runs| runs.iter().map(|run| run.id).collect::<Vec<_>>())
        };
        assert_eq!(find(1, &[]), Ok(vec![]));
        assert_eq!(find(2, &[]), Ok(vec![2]));
        let several = "There are several active runs, add an ID: 2 (run daily), 3 (run weekly)";
        assert_eq!(find(3, &[]), Err(several.to_owned()));
        assert_eq!(find(3, &[2]), Ok(vec![2]));
        // The waiting run comes first.
        assert_eq!(find(3, &[2, 1, 3, 2]), Ok(vec![3, 2]));
        assert_eq!(find(3, &[2, 4]), Err("There is no run 4".to_owned()));
    }

    #[test]
    fn list_of_runs() {
        let mut runs = [
            run(9, "run daily", Phase::Finished(Outcome::Failed)),
            run(10, "run daily", Phase::Running),
            run(11, "run daily", Phase::Running),
            run(12, "run daily", Phase::Waiting),
        ];
        runs[1].task = Some(CurrentTask {
            name: "Fight".to_owned(),
            index: 2,
            total: 3,
        });
        runs[3].waiting = Some(Waiting::Program);
        assert_eq!(describe(&runs[0]), "Run 9 (run daily) on waydroid: Failed");
        let table = runs_table(&runs, &TimeZone::UTC).to_string();
        let rows: Vec<_> = table
            .lines()
            .filter(|line| line.contains("daily"))
            .collect();
        assert_eq!(rows, [
            "| 9  | run daily | waydroid | 12-21 10:00 | Failed                      |",
            "| 10 | run daily | waydroid | 12-21 10:00 | Running: Fight (2/3)        |",
            "| 11 | run daily | waydroid | 12-21 10:00 | Running                     |",
            "| 12 | run daily | waydroid | 12-21 10:00 | Waiting for another program |",
        ]);
    }
}
