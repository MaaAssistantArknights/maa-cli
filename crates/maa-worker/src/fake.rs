//! A worker with a fake MaaCore, for the tests of programs that use this crate.
//!
//! The test binary starts itself with a filter that selects a test which calls
//! [`worker_process`].
//!
//! The controller's address tells the fake what to do: `bad` refuses the connection,
//! `hang` never answers, and with any other one it succeeds, but `drop` disconnects right
//! afterwards, `blind` has no screenshots, and instead of taking one, `resized` disconnects and
//! `vanish` crashes. With `sticky`, a `CloseDown` fails.
//!
//! The first custom task name, stage, plan filename or login account selects the behavior.
//!
//! | Name | Effect |
//! | --- | --- |
//! | `invalid`, `block` | is not accepted, or only after a minute |
//! | `fail` | fails |
//! | `long`, `stuck` | take a minute, but only `long` can be stopped |
//! | `late` | waits for a minute before the start |
//! | `delay` | waits for a minute after the end, and is reported as stopped as well if it is stopped then |
//! | `straggler` | takes a minute, and its only message arrives long after it was stopped |
//! | `disconnect`, `crash` | lose the connection or MaaCore |
//! | `offline` | finds the game offline after three battles, but succeeds when it is started again |
//! | `online` | fails as long as the game is offline |
//! | `report` | requests a report to the parameter `url` |
//!
//! All others succeed. Names joined with `+` do one after the other. A task with an `account_name`
//! also reports that it has switched to this account.
//!
//! What it is asked to do is added to the file `calls` in the user directory, for a task including
//! the parameter `times` or `loop_times`.

use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI32, Ordering::SeqCst},
        mpsc::{Receiver, Sender, channel},
    },
    thread::{self, sleep},
    time::{Duration, Instant},
};

use maa_core::Result as CoreResult;
use maa_types::{MessageKind, TaskType, primitive::AsstTaskId};
use serde_json::{Value, json};
use tokio::io::AsyncBufReadExt;

use crate::{
    CoreSpec, Launcher, Rejected, Task,
    serve::{self, ConnectParams, Core},
    worker::Process,
};

pub(crate) const MODE_PREFIX: &str = "worker-process-mode=";
pub(crate) const READY: &str = "worker process is ready";
const FAKE: &str = "fake";

pub(crate) const VERSION: &str = "v1.2.3";

/// The content of every screenshot, neither UTF-8 nor safe in a line.
pub const IMAGE: &[u8] = b"\x89PNG\r\n\x1a\n\0\xff";

/// Returns a launcher that runs the test with this path as a worker.
///
/// The test must do nothing but call [`worker_process`].
pub fn launcher(test: &str) -> Launcher {
    launcher_with_mode(test, FAKE)
}

/// Does nothing unless this process was started by a [`launcher`].
pub fn worker_process() {
    if std::env::args().any(|arg| arg.strip_prefix(MODE_PREFIX) == Some(FAKE)) {
        // The test harness has printed an incomplete line.
        println!("\n{READY}");
        serve();
        std::process::exit(0);
    }
}

pub(crate) fn serve() {
    serve::run::<FakeCore>().unwrap();
}

pub(crate) fn launcher_with_mode(test: &str, mode: &str) -> Launcher {
    let mut launcher = Launcher::new(std::env::current_exe().unwrap(), args(test, mode));
    launcher.in_test_harness = true;
    launcher
}

fn args(test: &str, mode: &str) -> [String; 4] {
    [
        test.to_owned(),
        format!("{MODE_PREFIX}{mode}"),
        "--exact".to_owned(),
        "--nocapture".to_owned(),
    ]
}

pub(crate) async fn skip_test_harness(mut process: Process) -> Process {
    let mut line = String::new();
    while !line.contains(READY) {
        line.clear();
        assert_ne!(process.stdout.read_line(&mut line).await.unwrap(), 0);
    }
    process
}

/// Behaves like MaaCore: one thread runs a task, another one delivers all messages in order.
pub(crate) struct FakeCore {
    state: Arc<State>,
    messages: Sender<(MessageKind, Value)>,
    wake: Sender<()>,
    user_dir: PathBuf,
    next_id: AtomicI32,
    address: Mutex<String>,
}

struct State {
    /// Set by a start, cleared by a stop or when the task has ended.
    active: AtomicBool,
    running: AtomicBool,
    /// The parameters of the tasks, including their names. More than one are only added to check
    /// them.
    tasks: Mutex<Vec<(AsstTaskId, Value)>>,
}

impl Core for FakeCore {
    fn load(_: &Path) -> Result<String, Rejected> {
        // Neither of these may get into the protocol.
        #[cfg(test)]
        {
            println!("output of Rust");
            // SAFETY: The buffer is valid for its length.
            unsafe { libc::write(1, c"output of C\n".as_ptr().cast(), 12) };
        }
        Ok(VERSION.to_owned())
    }

    fn init(
        _: &CoreSpec,
        user_dir: &Path,
        callback: impl Fn(MessageKind, Option<&str>) + Send + Sync + 'static,
    ) -> Result<Self, Rejected> {
        let state = Arc::new(State {
            active: AtomicBool::new(false),
            running: AtomicBool::new(false),
            tasks: Mutex::default(),
        });
        let (messages, queue) = channel::<(MessageKind, Value)>();
        thread::spawn(move || {
            for (kind, details) in queue {
                callback(kind, Some(&details.to_string()));
            }
        });
        let (wake, woken) = channel();
        let worker = (state.clone(), messages.clone());
        // The game stays offline even if MaaCore is replaced.
        let offline = user_dir.join("offline");
        thread::spawn(move || run_tasks(&worker.0, &worker.1, &woken, &offline));
        let core = Self {
            state,
            messages,
            wake,
            user_dir: user_dir.to_owned(),
            next_id: AtomicI32::new(1),
            address: Mutex::default(),
        };
        core.log("load");
        Ok(core)
    }

    fn connect(&self, params: ConnectParams<'_>) -> CoreResult<()> {
        let address = params.address;
        if let Some(extras) = params.extras {
            self.log(&format!("extras {} {extras}", params.config));
        }
        self.log(&format!("connect {address}"));
        self.address.lock().unwrap().replace_range(.., address);
        if matches!(address, "bad" | "fallback") {
            self.connection_info("ConnectFailed", "ConfigNotFound");
        }
        if address != "hang" {
            self.call_info(address != "bad");
        }
        if address == "drop" {
            self.connection_info("Disconnect", "Reconnect failed");
        }
        Ok(())
    }

    fn screencap(&self) -> CoreResult<()> {
        self.log("screencap");
        let address = self.address.lock().unwrap();
        match address.as_str() {
            "resized" => self.connection_info("ResolutionChanged", "Screencap size changed"),
            "vanish" => std::process::abort(),
            _ => {}
        }
        self.call_info(*address != "blind");
        Ok(())
    }

    fn click(&self, x: i32, y: i32) -> CoreResult<()> {
        self.log(&format!("click {x} {y}"));
        self.call_info((x, y) == (640, 360));
        Ok(())
    }

    fn image(&self) -> CoreResult<Option<Vec<u8>>> {
        // MaaCore clears it when the resolution has changed.
        let resized = *self.address.lock().unwrap() == "resized";
        Ok((!resized).then(|| IMAGE.to_vec()))
    }

    fn append(&self, task: &Task) -> CoreResult<AsstTaskId> {
        let mut params: Value = serde_json::from_str(task.params.get()).unwrap();
        let name = match task.kind {
            TaskType::Custom => params["task_names"][0].as_str(),
            TaskType::Fight => params["stage"].as_str(),
            TaskType::Copilot => params["filename"].as_str(),
            TaskType::StartUp => params["account_name"].as_str(),
            TaskType::CloseDown if *self.address.lock().unwrap() == "sticky" => Some("fail"),
            _ => None,
        }
        .unwrap_or(task.kind.to_str());
        let times = params.get("times").or_else(|| params.get("loop_times"));
        self.log(&match times.and_then(Value::as_i64) {
            Some(times) => format!("append {name} {times}"),
            None => format!("append {name}"),
        });
        match name {
            "invalid" => {
                // MaaCore sends this before it assigns an ID, and it can arrive much later.
                let messages = self.messages.clone();
                thread::spawn(move || {
                    sleep(Duration::from_millis(20));
                    let details = json!({ "taskid": 0, "what": "CopilotFileReadError" });
                    messages.send((MessageKind::SubTaskError, details)).unwrap();
                });
                return Err(maa_core::Error::MAAError);
            }
            "block" => {
                fs::write(self.user_dir.join("blocked"), "").unwrap();
                sleep(Duration::from_secs(60));
            }
            _ => {}
        }
        params["name"] = name.into();
        let id = self.next_id.fetch_add(1, SeqCst);
        self.state.tasks.lock().unwrap().push((id, params));
        Ok(id)
    }

    fn start(&self) -> CoreResult<()> {
        self.log("start");
        assert!(!self.state.running.swap(true, SeqCst));
        self.state.active.store(true, SeqCst);
        self.wake.send(()).unwrap();
        Ok(())
    }

    fn stop(&self) -> CoreResult<()> {
        self.log("stop");
        self.state.active.store(false, SeqCst);
        self.state.tasks.lock().unwrap().clear();
        Ok(())
    }

    fn running(&self) -> bool {
        self.state.running.load(SeqCst)
    }

    fn set_deployment_with_pause(&self, enabled: bool) -> CoreResult<()> {
        self.log(&format!("deployment_with_pause {enabled}"));
        Ok(())
    }
}

impl FakeCore {
    fn log(&self, call: &str) {
        // Tests that are not interested in it use a directory that does not exist.
        let file = File::options()
            .create(true)
            .append(true)
            .open(self.user_dir.join("calls"));
        if let Ok(mut file) = file {
            writeln!(file, "{call}").unwrap();
        }
    }

    fn call_info(&self, ret: bool) {
        let details = json!({ "details": { "ret": ret } });
        self.messages
            .send((MessageKind::AsyncCallInfo, details))
            .unwrap();
    }

    fn connection_info(&self, what: &str, why: &str) {
        let details = json!({ "what": what, "why": why });
        self.messages
            .send((MessageKind::ConnectionInfo, details))
            .unwrap();
    }
}

fn run_tasks(
    state: &State,
    messages: &Sender<(MessageKind, Value)>,
    woken: &Receiver<()>,
    offline: &Path,
) {
    for () in woken {
        run_task(state, messages, offline);
        state.active.store(false, SeqCst);
        state.running.store(false, SeqCst);
    }
}

fn run_task(state: &State, messages: &Sender<(MessageKind, Value)>, offline: &Path) {
    use MessageKind::*;

    let active = || state.active.load(SeqCst);
    let wait = |duration| {
        let start = Instant::now();
        while active() && start.elapsed() < duration {
            sleep(Duration::from_millis(1));
        }
    };
    let task = state.tasks.lock().unwrap().pop();
    let Some((id, params)) = task else { return };
    let name = params["name"].as_str().unwrap();
    if name == "straggler" {
        wait(Duration::from_secs(60));
        let messages = messages.clone();
        thread::spawn(move || {
            // Timers can be late by more than 100 ms.
            sleep(Duration::from_millis(1200));
            let _ = messages.send((TaskChainStopped, json!({ "taskid": id })));
        });
        return;
    }
    wait(match name {
        "late" => Duration::from_secs(60),
        _ => Duration::from_millis(5),
    });
    if !active() {
        // Stopped before it began, which MaaCore does not report either.
        return;
    }
    let send = |kind| messages.send((kind, json!({ "taskid": id }))).unwrap();

    send(TaskChainStart);
    if let Some(account) = params["account_name"].as_str() {
        let details = json!({
            "what": "AccountSwitch",
            "taskid": id,
            "details": { "account_name": account },
        });
        messages.send((SubTaskExtraInfo, details)).unwrap();
    }
    for step in name.split('+') {
        match step {
            #[cfg(test)]
            "orphan" => {
                use std::process::{Command, Stdio};

                #[expect(clippy::zombie_processes, reason = "it must outlive this process")]
                let _orphan = Command::new(std::env::current_exe().unwrap())
                    .args(args("testing::worker_process", "orphan"))
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap();
            }
            "disconnect" => {
                let details = json!({ "what": "Disconnect", "why": "Reconnect failed" });
                messages.send((ConnectionInfo, details)).unwrap();
                wait(Duration::from_secs(60));
            }
            "crash" => {
                // Let the messages arrive.
                sleep(Duration::from_millis(50));
                std::process::abort();
            }
            "offline" if params.get("account_name").is_some() => {
                // StartUp handles the prompt without interrupting the login.
                messages
                    .send((
                        SubTaskStart,
                        json!({
                            "taskchain": "StartUp", "subtask": "ProcessTask",
                            "details": { "task": "OfflineConfirm" },
                        }),
                    ))
                    .unwrap();
            }
            "offline" if !offline.exists() => {
                fs::write(offline, "").unwrap();
                let send = |kind, mut details: Value| {
                    details["taskid"] = id.into();
                    details["taskchain"] = "Fight".into();
                    messages.send((kind, details)).unwrap();
                };
                let series = json!({ "what": "FightTimes", "details": { "series": 3 } });
                send(SubTaskExtraInfo, series);
                for name in ["StartButton2", "OfflineConfirm"] {
                    let details = json!({ "subtask": "ProcessTask", "details": { "task": name } });
                    send(SubTaskStart, details);
                }
                // It ends right away, as if it had succeeded.
            }
            "offline" => fs::remove_file(offline).unwrap(),
            "report" => {
                let details = json!({
                    "subtask": "ReportToPenguinStats",
                    "url": params["params"]["url"],
                    "headers": {},
                    "body": "{}",
                });
                messages.send((ReportRequest, details)).unwrap();
            }
            "long" => wait(Duration::from_secs(60)),
            // Cannot be stopped.
            "stuck" => sleep(Duration::from_secs(60)),
            _ => wait(Duration::from_millis(5)),
        }
    }
    if !active() {
        send(TaskChainStopped);
        return;
    }
    send(if name == "fail" || name == "online" && offline.exists() {
        TaskChainError
    } else {
        TaskChainCompleted
    });
    send(AllTasksCompleted);
    // MaaCore still runs for a moment.
    wait(match name {
        "delay" => Duration::from_secs(60),
        _ => Duration::from_millis(5),
    });
    if !active() {
        send(TaskChainStopped);
    }
}
