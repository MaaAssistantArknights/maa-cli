//! `maa serve`, the process that lets other commands share devices, and the commands about its
//! runs.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use jiff::{Timestamp, tz::TimeZone};
use log::{error, warn};
use maa_daemon::{Client, Daemon, Listener, RunId, RunInfo, Waiting};
use maa_executor::{Executor, Outcome, Phase, TaskState};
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

/// Serves other commands until the first interrupt, and then cancels all runs.
pub fn serve(app: &AppContext, idle_timeout: Duration) -> Result<()> {
    let executor = executor(app)?;
    worker::block_on(async {
        let listener = Listener::bind(app.dirs().state()).context("Failed to start the daemon")?;
        println!("The daemon is ready");
        let daemon = Daemon::new(executor, idle_timeout);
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

/// Connects to the running daemon. Returns `None` if there is none.
pub async fn connect(app: &AppContext) -> Result<Option<Client>> {
    let client = Client::connect(app.dirs().state(), NAME).await;
    client.context("Failed to connect to `maa serve`")
}

/// Connects to the running daemon, which can have another version.
async fn connect_to_any(app: &AppContext) -> Result<Client> {
    let client = connect(app).await?;
    let client = client.context("There is no daemon, start it with `maa serve`")?;
    if let Err(error) = check_version(&client) {
        warn!("{error}");
    }
    Ok(client)
}

/// Returns an error if the daemon was started by another version of maa-cli.
pub fn check_version(client: &Client) -> Result<()> {
    let server = client.server();
    if server != NAME {
        bail!(
            "The daemon belongs to {server}, \
             run `maa service restart` or restart `maa serve` to use {NAME}"
        );
    }
    Ok(())
}

/// Lists all runs.
pub fn ps(app: &AppContext) -> Result<()> {
    worker::block_on(async {
        let mut client = connect_to_any(app).await?;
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
        let mut client = connect_to_any(app).await?;
        let id = match id {
            Some(id) => id,
            None => {
                let runs = client.runs().await?;
                active_run(&runs)?.context("There is no active run")?.id
            }
        };
        let run = client.subscribe(id).await?;
        if !run.info.finished {
            println!("{}", describe(&run.info));
        }
        // The run goes on if this is interrupted.
        let run = ActiveRun::Remote(run);
        let info = run.follow(std::future::pending()).await?;
        println!("{}", describe(&info));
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
        let mut client = connect_to_any(app).await?;
        let runs = client.runs().await?;
        let runs = runs_to_cancel(&runs, ids)?;
        if runs.is_empty() {
            println!("There is no active run");
        }
        for RunInfo { id, name, .. } in runs {
            client.cancel(*id).await?;
            println!("Cancelling run {id} ({name})");
        }
        Ok(())
    })?
}

/// Returns the runs that have to be cancelled, in this order.
fn runs_to_cancel(runs: &[RunInfo], mut ids: Vec<RunId>) -> Result<Vec<&RunInfo>> {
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
    found.retain(|run| !run.finished);
    Ok(found)
}

/// Returns the only run that has not ended, if there is one.
fn active_run(runs: &[RunInfo]) -> Result<Option<&RunInfo>> {
    let active: Vec<_> = runs.iter().filter(|run| !run.finished).collect();
    if active.len() > 1 {
        let active: Vec<_> = active
            .iter()
            .map(|RunInfo { id, name, .. }| format!("{id} ({name})"))
            .collect();
        bail!(
            "There are several active runs, add an ID: {}",
            active.join(", ")
        );
    }
    Ok(active.first().copied())
}

fn runs_table(runs: &[RunInfo], timezone: &TimeZone) -> Table {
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

fn describe(run: &RunInfo) -> String {
    let RunInfo {
        id, name, device, ..
    } = run;
    format!("Run {id} ({name}) on {device}: {}", state(run))
}

fn state(run: &RunInfo) -> String {
    let state = match (run.waiting, run.status.phase) {
        (Some(Waiting::Program), _) => "Waiting for another program",
        (Some(Waiting::Runs), _) | (None, Phase::Waiting) => "Waiting",
        (None, Phase::Preparing) => "Preparing",
        (None, Phase::Running) => {
            let tasks = run
                .status
                .sessions
                .iter()
                .flat_map(|session| &session.tasks);
            let count = tasks.clone().count();
            let mut tasks = tasks.zip(1..);
            if let Some((task, index)) = tasks.find(|(task, _)| task.state == TaskState::Running) {
                let name = task.name.as_deref().unwrap_or(task.kind.to_str());
                return format!("Running: {name} ({index}/{count})");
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
    use maa_executor::{RunStatus, SessionStatus, TaskStatus};
    use maa_types::TaskType;

    use super::*;

    fn run(id: RunId, name: &str, phase: Phase) -> RunInfo {
        RunInfo {
            id,
            name: name.to_owned(),
            device: "waydroid".to_owned(),
            finished: matches!(phase, Phase::Finished(_)),
            client: NAME.to_owned(),
            submitted_at: "2026-12-21T10:00:59Z".parse().unwrap(),
            waiting: None,
            status: RunStatus {
                phase,
                sessions: Vec::new(),
                errors: Vec::new(),
            },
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
        let task = |name: Option<&str>, kind, state| TaskStatus {
            name: name.map(str::to_owned),
            kind,
            state,
            started_at: None,
            ended_at: None,
            detail: None,
        };
        let running = |state| {
            let session = |tasks| SessionStatus { name: None, tasks };
            vec![
                session(vec![task(None, TaskType::StartUp, TaskState::Succeeded)]),
                session(vec![
                    task(None, TaskType::Fight, state),
                    task(Some("shop"), TaskType::Mall, TaskState::Pending),
                ]),
            ]
        };
        let mut runs = [
            run(9, "run daily", Phase::Finished(Outcome::Failed)),
            run(10, "run daily", Phase::Running),
            run(11, "run daily", Phase::Running),
            run(12, "run daily", Phase::Waiting),
        ];
        runs[1].status.sessions = running(TaskState::Running);
        runs[2].status.sessions = running(TaskState::Pending);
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
