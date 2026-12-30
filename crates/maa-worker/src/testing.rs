//! Worker processes for tests: the test binary starts itself with a filter that selects
//! [`worker_process`].

use std::{
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    thread::sleep,
    time::Duration,
};

use maa_run_types::{Adb, AdbConnection, AdbTouchMode, Controller};
use maa_types::{ClientType, TaskType};
use serde_json::json;

use crate::{
    Connection, CoreSpec, Event, Events, Launcher, Rejected, Result, Task, Worker,
    fake::{self, MODE_PREFIX, READY, VERSION},
    protocol::{self, Launch, PROTOCOL_VERSION, Request, Response, Value as Reply},
    worker::Timeouts,
};

/// How long a process survives that a worker has left behind.
pub(crate) const ORPHAN_LIFETIME: Duration = Duration::from_secs(5);

/// How many messages the process writes before it crashes.
pub(crate) const CRASH_MESSAGES: usize = 200;

pub(crate) fn launcher(mode: &str) -> Launcher {
    fake::launcher_with_mode("testing::worker_process", mode)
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
    launcher(mode).start(&launch, timeouts, drop).await
}

pub(crate) fn spec(locks: &[PathBuf]) -> CoreSpec {
    CoreSpec {
        library: "missing".into(),
        resources: vec![],
        ocr: None,
        locks: locks.to_vec(),
    }
}

pub(crate) fn adb(address: &str) -> AdbConnection {
    AdbConnection {
        adb_path: "adb".to_owned(),
        address: address.to_owned(),
        adb_lite: false,
    }
}

/// The address tells [`FakeCore`](fake::FakeCore) what to do.
pub(crate) fn connection(address: &str) -> Connection {
    Connection {
        client_type: ClientType::Official,
        controller: Controller::Adb(Adb {
            adb: adb(address),
            config: "General".to_owned(),
            touch_mode: AdbTouchMode::MaaTouch,
        }),
    }
}

/// The name tells [`FakeCore`](fake::FakeCore) what to do.
pub(crate) fn task(name: &str) -> Task {
    Task::new(TaskType::Custom, &json!({ "task_names": [name] })).unwrap()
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
        "fake" => fake::serve(),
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
            let message = Event::Message(maa_callback::Event::new(
                maa_callback::EventKind::TaskChainStart,
            ));
            let message = protocol::encode(&Response::Event(message), &[]).unwrap();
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
