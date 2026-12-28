//! A daemon with a fake MaaCore, see [`maa_worker::fake`].

use std::{
    fs,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use maa_executor::Executor;
use maa_run_types::{
    Adb, AdbConnection, AutoReconnect, Behavior, CoreSpec, DeviceKind, DeviceSpec, EnvPlan,
    GenericController, Outcome, Phase, RunPlan, SessionPlan, TaskPlan, TaskState,
};
use maa_types::{ClientType, TaskType};
use maa_worker::fake;
use serde_json::{Map, Value};
use tempfile::TempDir;
use tokio::{sync::oneshot, task::JoinHandle, time::sleep};

use crate::{
    Daemon, Listener, Notification, Result, RunInfo, Submission, SubmittedRun, WhenBusy, serve,
};

pub(crate) const IDLE_TIMEOUT: Duration = Duration::from_secs(1);

/// Does nothing unless it is started as a worker.
#[test]
fn worker_process() {
    fake::worker_process();
}

pub(crate) struct Program {
    pub dir: TempDir,
    pub daemon: Daemon,
}

impl Program {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("core/resource")).unwrap();
        let daemon = Daemon::new(executor(&dir), IDLE_TIMEOUT);
        Self { dir, daemon }
    }

    /// Returns another program that controls the same devices.
    pub fn other_program(&self) -> Executor {
        executor(&self.dir)
    }

    pub fn spec(&self, address: &str) -> DeviceSpec {
        DeviceSpec {
            core: CoreSpec {
                library: self.dir.path().join("core/library"),
                ocr: None,
                resources: vec![self.dir.path().join("core")],
                locks: vec![],
            },
            client_type: ClientType::YoStarEN,
            device: DeviceKind::Generic {
                controller: GenericController::Adb(Adb {
                    adb: AdbConnection {
                        adb_path: self.dir.path().join("adb").to_str().unwrap().to_owned(),
                        address: address.to_owned(),
                        adb_lite: false,
                    },
                    config: "General".to_owned(),
                    touch_mode: Default::default(),
                }),
            },
        }
    }

    /// Creates a submission with a task whose name tells the fake what to do.
    pub fn submission(&self, address: &str, task: &str) -> Submission {
        let task = TaskPlan {
            name: None,
            params: maa_run_types::TaskParams::from_params(
                TaskType::Custom,
                Map::from_iter([("name".to_owned(), Value::from(task))]),
            )
            .unwrap(),
        };
        Submission {
            name: "test".to_owned(),
            device: self.spec(address),
            plan: RunPlan {
                sessions: vec![SessionPlan {
                    name: None,
                    login: None,
                    tasks: vec![task],
                }],
                close_game: false,
                environment: EnvPlan::default(),
                behavior: Behavior {
                    auto_reconnect: AutoReconnect::Never,
                    deployment_with_pause: false,
                },
            },
            when_busy: WhenBusy::Queue,
            detached: false,
        }
    }

    pub async fn submit(&self, submission: Submission) -> Result<SubmittedRun> {
        self.daemon.submit("test/1.0", submission).await
    }

    /// Submits a run that leaves the game open.
    pub async fn run(&self, address: &str, task: &str) -> SubmittedRun {
        let submission = self.submission(address, task);
        self.submit(submission).await.unwrap()
    }

    /// Returns how often MaaCore has done this on the device since the last time.
    pub fn count_calls(&self, address: &str, call: &str) -> usize {
        let calls = fs::read_to_string(self.calls_path(address)).unwrap_or_default();
        calls.lines().filter(|line| line.starts_with(call)).count()
    }

    pub fn calls_path(&self, address: &str) -> PathBuf {
        self.dir.path().join("devices").join(address).join("calls")
    }
}

/// A daemon that serves clients.
pub(crate) struct Server {
    pub program: Program,
    pub state_dir: TempDir,
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl Server {
    pub fn start() -> Self {
        Self::start_with(|executor| Daemon::new(executor, IDLE_TIMEOUT))
    }

    pub fn start_with(make: impl FnOnce(Executor) -> Daemon) -> Self {
        let program = Program::new();
        let daemon = make(program.other_program());
        let state_dir = tempfile::tempdir().unwrap();
        let listener = Listener::bind(state_dir.path()).unwrap();
        let (stop, stopped) = oneshot::channel();
        let task = tokio::spawn(serve(daemon, listener, "server/1.0", async {
            let _ = stopped.await;
        }));
        Self {
            program,
            state_dir,
            stop,
            task,
        }
    }

    pub async fn stop(self) {
        self.stop.send(()).unwrap();
        self.task.await.unwrap();
    }
}

fn executor(dir: &TempDir) -> Executor {
    Executor {
        launcher: fake::launcher("testing::worker_process"),
        state_dir: dir.path().to_owned(),
        agent: reqwest::Client::new(),
    }
}

/// Waits until the run has finished, and returns the final state.
pub(crate) async fn finish(run: &mut SubmittedRun) -> Arc<RunInfo> {
    let mut last = None;
    while let Some(notification) = run.notifications.recv().await {
        if let Notification::Updated(info) = notification {
            last = Some(info);
        }
    }
    let info = last.unwrap();
    assert!(info.finished && info.waiting.is_none());
    info
}

/// Waits until the task of a run is running.
pub(crate) async fn wait_for_task(run: &mut SubmittedRun) {
    wait_for(run, |info| {
        info.status.sessions[0].tasks[0].state == TaskState::Running
    })
    .await;
}

pub(crate) async fn wait_for(run: &mut SubmittedRun, condition: impl Fn(&RunInfo) -> bool) {
    loop {
        if let Notification::Updated(info) = run.notifications.recv().await.unwrap()
            && condition(&info)
        {
            return;
        }
    }
}

pub(crate) async fn wait_until(condition: impl Fn() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(start.elapsed() < Duration::from_secs(20));
        sleep(Duration::from_millis(10)).await;
    }
}

pub(crate) fn outcome(info: &Arc<RunInfo>) -> Outcome {
    match info.status.phase {
        Phase::Finished(outcome) => outcome,
        phase => panic!("not finished: {phase:?}"),
    }
}
