//! Fake worker processes: the test binary starts itself with a filter that selects [`fake_worker`].

use std::{ffi::OsString, io::BufRead, path::Path, time::Duration};

use serde_json::{Value, json};

use crate::{
    CoreSpec, Launcher, Timeouts,
    protocol::{Message, PROTOCOL_VERSION, Request},
};

const MODE_PREFIX: &str = "fake-worker-mode=";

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

    // The test harness has printed an incomplete line.
    println!();
    let send = |message: &Message| println!("{}", serde_json::to_string(message).unwrap());
    let reply = |value: Value| send(&Message::Reply(Ok(value)));
    send(&Message::Hello {
        protocol: PROTOCOL_VERSION + u32::from(mode == "newer"),
    });

    for line in std::io::stdin().lock().lines() {
        match serde_json::from_str(&line.unwrap()).unwrap() {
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
