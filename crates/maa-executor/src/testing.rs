//! Devices with a fake MaaCore, see [`maa_worker::fake`].

use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

use maa_run_types::{
    Adb, AdbConnection, DeviceKind, GenericController, LdPlayerController, MuMuController,
    WaydroidController, WindowsInstance,
};
use maa_types::{ClientType, TaskType};
use maa_worker::fake;
use serde_json::{Map, Value};
use tempfile::TempDir;
use tokio::time::sleep;

use crate::{
    AutoReconnect, Behavior, CoreSpec, Device, DeviceSpec, EnvPlan, Event, Events, Executor, Login,
    Outcome, Phase, Run, RunPlan, RunStatus, SessionPlan, TaskPlan, TaskState,
};

const LONG: Duration = Duration::from_secs(20);

/// Does nothing unless it is started as a worker.
#[test]
fn worker_process() {
    fake::worker_process();
}

/// A program with a state directory of its own.
pub(crate) struct Program {
    dir: TempDir,
    pub executor: Executor,
}

impl Program {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let executor = Executor {
            launcher: fake::launcher("testing::worker_process"),
            state_dir: dir.path().to_owned(),
            agent: reqwest::Client::new(),
        };
        Self { dir, executor }
    }

    pub fn open(&self, address: &str) -> Device {
        self.executor.open(spec(address)).unwrap()
    }

    /// Returns what MaaCore was asked to do on the device.
    pub fn calls(&self, device: &str) -> String {
        fs::read_to_string(self.calls_path(device)).unwrap_or_default()
    }

    /// Returns what MaaCore was asked to do on the device since the last time.
    pub fn take_calls(&self, device: &str) -> Vec<String> {
        let calls = self.calls(device);
        let _ = fs::remove_file(self.calls_path(device));
        calls.lines().map(ToOwned::to_owned).collect()
    }

    fn calls_path(&self, device: &str) -> PathBuf {
        self.dir.path().join("devices").join(device).join("calls")
    }
}

pub(crate) fn spec(address: &str) -> DeviceSpec {
    DeviceSpec {
        core: CoreSpec {
            library: "".into(),
            ocr: None,
            resources: vec![],
            locks: vec![],
        },
        client_type: ClientType::YoStarEN,
        device: DeviceKind::Generic {
            controller: GenericController::Adb(Adb {
                adb: AdbConnection {
                    adb_path: "adb".to_owned(),
                    address: address.to_owned(),
                    adb_lite: false,
                },
                config: "General".to_owned(),
                touch_mode: Default::default(),
            }),
        },
    }
}

pub(crate) fn waydroid_spec() -> DeviceSpec {
    DeviceSpec {
        device: DeviceKind::Waydroid {
            adb_path: "adb".to_owned(),
            controller: WaydroidController::Adb {
                config: "Waydroid".to_owned(),
                touch_mode: Default::default(),
                adb_lite: false,
            },
        },
        ..spec("")
    }
}

pub(crate) fn windows_device(mumu: bool, index: u16) -> DeviceKind {
    let instance = WindowsInstance {
        manager: "manager".into(),
        path: "emulator".into(),
        index,
        adb_path: "adb".into(),
        adb_lite: false,
    };
    if mumu {
        DeviceKind::MuMu {
            instance,
            controller: MuMuController::MuMu {
                touch_mode: Default::default(),
            },
        }
    } else {
        DeviceKind::LdPlayer {
            instance,
            controller: LdPlayerController::LdPlayer {
                touch_mode: Default::default(),
            },
        }
    }
}

/// Creates a task whose name tells the fake what to do.
pub(crate) fn task(name: &str) -> TaskPlan {
    // The fake pretends that this is what goes offline.
    let kind = if name.starts_with("offline") {
        TaskType::Fight
    } else {
        TaskType::Custom
    };
    let params = Map::from_iter([("name".to_owned(), Value::from(name))]);
    TaskPlan {
        name: None,
        params: crate::TaskParams::from_params(kind, params).unwrap(),
    }
}

/// Creates a plan with these sessions, each of which consists of an account to log in to and the
/// tasks. Without an account, the session does not log in. The account tells the fake what to do,
/// like the names of the tasks.
pub(crate) fn plan(sessions: &[(&str, &[&str])]) -> RunPlan {
    let session = |(login, tasks): &(&str, &[&str])| SessionPlan {
        name: None,
        login: (!login.is_empty()).then(|| Login {
            account: Some((*login).to_owned()),
        }),
        tasks: tasks.iter().map(|name| task(name)).collect(),
    };
    RunPlan {
        sessions: sessions.iter().map(session).collect(),
        close_game: false,
        environment: EnvPlan::default(),
        behavior: Behavior {
            auto_reconnect: AutoReconnect::Never,
            deployment_with_pause: false,
        },
    }
}

pub(crate) fn states(status: &RunStatus) -> Vec<Vec<TaskState>> {
    let sessions = status.sessions.iter();
    sessions
        .map(|session| session.tasks.iter().map(|task| task.state).collect())
        .collect()
}

pub(crate) fn outcome(status: &RunStatus) -> Outcome {
    match status.phase {
        Phase::Finished(outcome) => outcome,
        phase => panic!("not finished: {phase:?}"),
    }
}

/// Executes a plan and returns the final status.
///
/// This also checks that applying the events leads to the same status.
pub(crate) async fn execute(device: &mut Device, plan: RunPlan) -> RunStatus {
    let mut followed = RunStatus::new(&plan);
    let (run, mut events) = device.run(plan).unwrap();
    while let Some(event) = events.recv().await {
        followed.apply(&event);
        // The status may only be ahead of the events.
        if let Event::Task { at, state, .. } = event
            && state.is_final()
        {
            assert_eq!(
                run.status().sessions[at.session].tasks[at.task].state,
                state
            );
        }
    }
    let status = run.wait().await.unwrap();
    assert_eq!(*status, followed);
    followed
}

/// Waits until this task runs.
pub(crate) async fn wait_for_task(events: &mut Events, task: usize) {
    loop {
        if let Event::Task { at, state, .. } = events.recv().await.unwrap()
            && at.task == task
            && state == TaskState::Running
        {
            return;
        }
    }
}

pub(crate) async fn cancel(run: &Run) -> RunStatus {
    let start = Instant::now();
    run.cancel();
    let status = run.wait().await.unwrap();
    assert!(start.elapsed() < LONG);
    (*status).clone()
}

pub(crate) async fn wait_until(condition: impl Fn() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(start.elapsed() < LONG);
        sleep(Duration::from_millis(10)).await;
    }
}
