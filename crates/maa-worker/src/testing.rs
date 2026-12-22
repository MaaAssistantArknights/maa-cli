//! Fake worker processes: the test binary starts itself with a filter that selects [`fake_worker`].

use std::{
    ffi::OsString,
    io::BufRead,
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

use base64::prelude::{BASE64_STANDARD, Engine};
use serde_json::{Value, json};

use crate::{
    CoreSpec, Launcher, Timeouts, lock,
    protocol::{Message, PROTOCOL_VERSION, Request},
    server::{Core, Output},
};

const MODE_PREFIX: &str = "fake-worker-mode=";

/// How long a process started by the fake worker in mode `orphan` survives it.
pub(crate) const ORPHAN_LIFETIME: Duration = Duration::from_secs(5);

/// Contains bytes that are neither UTF-8 nor safe in a line.
pub(crate) const IMAGE: &[u8] = b"\x89PNG\r\n\x1a\n\0\xff";

pub(crate) fn launcher(mode: &str) -> Launcher {
    Launcher {
        timeouts: Timeouts {
            call: Duration::from_secs(2),
            ..Timeouts::default()
        },
        ..Launcher::new(
            std::env::current_exe().unwrap(),
            [
                "testing::fake_worker".to_owned(),
                format!("{MODE_PREFIX}{mode}"),
                "--exact".to_owned(),
                "--nocapture".to_owned(),
            ]
            .map(OsString::from),
        )
    }
}

pub(crate) fn spec(dir: &Path) -> CoreSpec {
    CoreSpec {
        library: dir.join("libMaaCore"),
        user_dir: dir.join("state"),
        ocr: None,
        resources: vec![dir.to_path_buf()],
        locks: vec![],
    }
}

/// Does nothing unless it is started by [`launcher`].
#[test]
fn fake_worker() {
    let Some(mode) =
        std::env::args().find_map(|arg| Some(arg.strip_prefix(MODE_PREFIX)?.to_owned()))
    else {
        return;
    };
    if mode == "real" {
        crate::serve().unwrap();
        std::process::exit(0);
    }
    if mode == "sleep" {
        std::thread::sleep(ORPHAN_LIFETIME);
        return;
    }

    // The test harness has printed an incomplete line.
    println!();
    let send = |message: &Message| println!("{}", serde_json::to_string(message).unwrap());
    let reply = |value: Value| send(&Message::Reply(Ok(value)));
    send(&Message::Hello {
        protocol: PROTOCOL_VERSION + u32::from(mode == "newer"),
    });

    let mut core = Core::new(Output::default());
    for line in std::io::stdin().lock().lines() {
        match serde_json::from_str(&line.unwrap()).unwrap() {
            // The locks are the real ones.
            Request::Load(spec) => send(&Message::Reply(
                lock::hold_shared(&spec.locks).map(|()| Value::Null),
            )),
            request @ Request::LockDevice(_) => send(&Message::Reply(core.handle(request))),
            Request::Version(library) => reply(json!(library)),
            Request::Image if mode == "garbled" => reply(json!("?")),
            Request::Image if mode == "busy" => reply(json!(BASE64_STANDARD.encode(IMAGE))),
            Request::Start if mode == "orphan" => {
                let sleep = launcher("sleep");
                #[expect(clippy::zombie_processes, reason = "it must outlive this process")]
                let _orphan = Command::new(sleep.program)
                    .args(sleep.args)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap();
                reply(Value::Null);
            }
            Request::Running => reply(json!(mode == "busy")),
            Request::Start if mode == "hang" => {}
            Request::Start if mode == "crash" => {
                println!(
                    "{}",
                    json!({"Callback": {"kind": "TaskChainStart", "details": null}})
                );
                std::process::exit(3);
            }
            Request::Shutdown => {
                reply(Value::Null);
                std::process::exit(0);
            }
            _ => reply(Value::Null),
        }
    }
    std::process::exit(0);
}
