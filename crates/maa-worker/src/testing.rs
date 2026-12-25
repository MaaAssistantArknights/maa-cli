//! Worker processes for tests: the test binary starts itself with a filter that selects
//! [`worker_process`].

use std::{
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI32, Ordering::SeqCst},
        mpsc::{Receiver, Sender, channel},
    },
    thread::{self, sleep},
    time::{Duration, Instant},
};

use maa_core::Result as CoreResult;
use maa_types::{ClientType, MessageKind, TaskType, TouchMode, primitive::AsstTaskId};
use serde_json::{Value, json, value::RawValue};
use tokio::io::AsyncBufReadExt;

use crate::{
    Connection, CoreMessage, CoreSpec, Events, Launcher, Rejected, Result, Task, Worker,
    protocol::{self, Launch, PROTOCOL_VERSION, Request, Response, Value as Reply},
    serve::{self, Core},
    worker::{Process, Timeouts},
};

const MODE_PREFIX: &str = "worker-process-mode=";
const READY: &str = "worker process is ready";

/// How long a process survives that a worker has left behind.
pub(crate) const ORPHAN_LIFETIME: Duration = Duration::from_secs(5);

/// How many messages the process writes before it crashes.
pub(crate) const CRASH_MESSAGES: usize = 200;

pub(crate) const VERSION: &str = "v1.2.3";

/// Neither UTF-8 nor safe in a line.
pub(crate) const IMAGE: &[u8] = b"\x89PNG\r\n\x1a\n\0\xff";

pub(crate) fn launcher(mode: &str) -> Launcher {
    let mut launcher = Launcher::new(std::env::current_exe().unwrap(), args(mode));
    launcher.in_test_harness = true;
    launcher
}

fn args(mode: &str) -> [String; 4] {
    [
        "testing::worker_process".to_owned(),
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

/// Start a worker that writes to this directory.
pub(crate) async fn launch_with(
    mode: &str,
    dir: &Path,
    locks: &[PathBuf],
    timeouts: Timeouts,
) -> Result<(Worker, Events)> {
    let launch = Launch::Worker {
        core: spec(locks),
        user_dir: dir.to_owned(),
    };
    launcher(mode).start(&launch, timeouts).await
}

pub(crate) fn spec(locks: &[PathBuf]) -> CoreSpec {
    CoreSpec {
        library: "missing".into(),
        resources: vec![],
        ocr: None,
        locks: locks.to_vec(),
    }
}

/// The address tells [`FakeCore`] what to do.
pub(crate) fn connection(address: &str) -> Connection {
    Connection {
        adb_path: "adb".to_owned(),
        address: address.to_owned(),
        config: "General".to_owned(),
        client_type: ClientType::Official,
        touch_mode: TouchMode::MaaTouch,
        adb_lite: false,
    }
}

/// The name tells [`FakeCore`] what to do.
pub(crate) fn task(name: &str) -> Task {
    Task::new(TaskType::Custom, &json!({ "name": name })).unwrap()
}

pub(crate) fn tasks(names: &[&str]) -> Vec<Task> {
    names.iter().map(|name| task(name)).collect()
}

/// Does nothing unless it is started by [`launcher`].
#[test]
fn worker_process() {
    let mode = std::env::args().find_map(|arg| Some(arg.strip_prefix(MODE_PREFIX)?.to_owned()));
    let Some(mode) = mode else { return };
    // The test harness has printed an incomplete line.
    println!("\n{READY}");

    let hello = |protocol| println!("{}", json!({ "Hello": { "protocol": protocol } }));
    match mode.as_str() {
        "real" => crate::serve().unwrap(),
        "fake" => serve::run::<FakeCore>().unwrap(),
        "owner" => own_a_stuck_worker(),
        "orphan" => sleep(ORPHAN_LIFETIME),
        "newer" => {
            hello(PROTOCOL_VERSION + 1);
            wait_for_eof();
        }
        "garbled" => {
            println!("{{}}");
            wait_for_eof();
        }
        "silent" => wait_for_eof(),
        "many_replies" => {
            hello(PROTOCOL_VERSION);
            let reply = Reply::Version(VERSION.to_owned());
            let reply = protocol::encode(&Response::Reply(Ok(reply)), &[]);
            write(&reply.unwrap().repeat(3));
            wait_for_eof();
        }
        "half" => {
            hello(PROTOCOL_VERSION);
            write(&[1, 0]);
            wait_for_eof();
        }
        "rejected" => {
            let user_dir = answer_launch(Err(Rejected::VersionRemoved));
            // Never arrives if the owner kills this process instead.
            protocol::read::<Request>(&mut io::stdin().lock()).unwrap();
            fs::write(user_dir.join("ended"), "").unwrap();
        }
        "stuck" => {
            answer_launch(Ok(Reply::Version(VERSION.to_owned())));
            wait_for_eof();
        }
        "crash" => {
            answer_launch(Ok(Reply::Version(VERSION.to_owned())));
            let message = CoreMessage {
                kind: MessageKind::SubTaskStart,
                details: RawValue::NULL.to_owned(),
            };
            let message = protocol::encode(&Response::Message(message), &[]).unwrap();
            write(&message.repeat(CRASH_MESSAGES));
            // In the middle of the next one.
            write(&message[..message.len() / 2]);
            std::process::abort();
        }
        "exit" => {}
        mode => panic!("unknown mode {mode}"),
    }
    std::process::exit(0);
}

/// Pretend to load MaaCore, and return the user directory.
fn answer_launch(result: Result<Reply, Rejected>) -> PathBuf {
    println!("{}", json!({ "Hello": { "protocol": PROTOCOL_VERSION } }));
    let (launch, _) = protocol::read(&mut io::stdin().lock()).unwrap();
    write(&protocol::encode(&Response::Reply(result), &[]).unwrap());
    match launch {
        Launch::Worker { user_dir, .. } => user_dir,
        Launch::Version { .. } => panic!("only the version was asked for"),
    }
}

fn write(bytes: &[u8]) {
    let mut stdout = io::stdout().lock();
    stdout.write_all(bytes).unwrap();
    stdout.flush().unwrap();
}

fn wait_for_eof() {
    for line in io::stdin().lock().split(b'\n') {
        line.unwrap();
    }
}

/// Block the worker in a call of MaaCore, so that it cannot notice anything by itself.
#[tokio::main(flavor = "current_thread")]
async fn own_a_stuck_worker() {
    let dir = std::env::current_dir().unwrap();
    let locks = [dir.join("core.lock")];
    let (mut worker, _events) = launch_with("fake", &dir, &locks, Timeouts::default())
        .await
        .unwrap();
    worker.check(&tasks(&["block"])).await.unwrap();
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
    /// More than one are only added to check them.
    tasks: Mutex<Vec<(AsstTaskId, String)>>,
}

impl Core for FakeCore {
    fn load(_: &Path) -> Result<String, Rejected> {
        // Neither of these may get into the protocol.
        println!("output of Rust");
        // SAFETY: The buffer is valid for its length.
        unsafe { libc::write(1, c"output of C\n".as_ptr().cast(), 12) };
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
        thread::spawn(move || run_tasks(&worker.0, &worker.1, &woken));
        Ok(Self {
            state,
            messages,
            wake,
            user_dir: user_dir.to_owned(),
            next_id: AtomicI32::new(1),
            address: Mutex::default(),
        })
    }

    fn connect(&self, connection: &Connection) -> CoreResult<()> {
        let address = connection.address.as_str();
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
        let address = self.address.lock().unwrap();
        if *address == "resized" {
            self.connection_info("ResolutionChanged", "Screencap size changed");
        }
        self.call_info(*address != "blind");
        Ok(())
    }

    fn click(&self, x: i32, y: i32) -> CoreResult<()> {
        self.call_info((x, y) == (640, 360));
        Ok(())
    }

    fn image(&self) -> CoreResult<Option<Vec<u8>>> {
        Ok(Some(IMAGE.to_vec()))
    }

    fn append(&self, task: &Task) -> CoreResult<AsstTaskId> {
        let params: Value = serde_json::from_str(task.params.get()).unwrap();
        let name = params["name"].as_str().unwrap();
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
        let id = self.next_id.fetch_add(1, SeqCst);
        self.state.tasks.lock().unwrap().push((id, name.to_owned()));
        Ok(id)
    }

    fn start(&self) -> CoreResult<()> {
        assert!(!self.state.running.swap(true, SeqCst));
        self.state.active.store(true, SeqCst);
        self.wake.send(()).unwrap();
        Ok(())
    }

    fn stop(&self) -> CoreResult<()> {
        self.state.active.store(false, SeqCst);
        self.state.tasks.lock().unwrap().clear();
        Ok(())
    }

    fn running(&self) -> bool {
        self.state.running.load(SeqCst)
    }

    fn set_deployment_with_pause(&self, _: bool) -> CoreResult<()> {
        Ok(())
    }
}

impl FakeCore {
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

fn run_tasks(state: &State, messages: &Sender<(MessageKind, Value)>, woken: &Receiver<()>) {
    for () in woken {
        run_task(state, messages);
        state.active.store(false, SeqCst);
        state.running.store(false, SeqCst);
    }
}

fn run_task(state: &State, messages: &Sender<(MessageKind, Value)>) {
    use MessageKind::*;

    let active = || state.active.load(SeqCst);
    let wait = |duration| {
        let start = Instant::now();
        while active() && start.elapsed() < duration {
            sleep(Duration::from_millis(1));
        }
    };
    let task = state.tasks.lock().unwrap().pop();
    let Some((id, name)) = task else { return };
    if name == "straggler" {
        // Its last message arrives long after MaaCore does not run any more.
        wait(Duration::from_secs(60));
        let messages = messages.clone();
        thread::spawn(move || {
            // Timers can be late by more than 100 ms.
            sleep(Duration::from_millis(1200));
            let _ = messages.send((TaskChainStopped, json!({ "taskid": id })));
        });
        return;
    }
    wait(match name.as_str() {
        "late" => Duration::from_secs(60),
        _ => Duration::from_millis(5),
    });
    if !active() {
        // Stopped before it began, which MaaCore does not report either.
        return;
    }
    let send = |kind| messages.send((kind, json!({ "taskid": id }))).unwrap();

    send(TaskChainStart);
    match name.as_str() {
        "orphan" => {
            #[expect(clippy::zombie_processes, reason = "it must outlive this process")]
            let _orphan = Command::new(std::env::current_exe().unwrap())
                .args(args("orphan"))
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
        "long" => wait(Duration::from_secs(60)),
        _ => wait(Duration::from_millis(5)),
    }
    if !active() {
        send(TaskChainStopped);
        return;
    }
    send(TaskChainCompleted);
    send(AllTasksCompleted);
    // MaaCore still runs for a moment.
    wait(Duration::from_millis(5));
    if !active() {
        send(TaskChainStopped);
    }
}
