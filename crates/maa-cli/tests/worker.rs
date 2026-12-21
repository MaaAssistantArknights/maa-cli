//! Run `maa worker` with the installed MaaCore. No device is needed.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use maa_types::{ClientType, MessageKind, TaskType, primitive::AsstTaskId};
use maa_worker::{CallError, CoreSpec, Error, InstanceOptions, Launcher, Worker, WorkerSlot};
use serde_json::json;

fn launcher() -> Launcher {
    Launcher::new(env!("CARGO_BIN_EXE_maa"), ["worker".into()])
}

fn spec(user_dir: &Path) -> CoreSpec {
    let resource = maa_dirs::find_resource().unwrap();
    CoreSpec {
        library: maa_dirs::find_library()
            .unwrap()
            .join(maa_dirs::MAA_CORE_LIB),
        user_dir: user_dir.to_path_buf(),
        ocr: None,
        resources: vec![resource.parent().unwrap().to_path_buf()],
        locks: vec![],
    }
}

/// Wait until MaaCore reports the start of the given task
fn wait_for_start(worker: &mut Worker, id: AsstTaskId) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while worker
        .next_callback(Duration::from_secs(1))
        .unwrap()
        .is_none_or(|callback| {
            callback.kind != MessageKind::TaskChainStart || callback.details["taskid"] != id
        })
    {
        assert!(Instant::now() < deadline, "task {id} did not start");
    }
}

#[test]
fn missing_library() {
    let dir = tempfile::tempdir().unwrap();
    let spec = CoreSpec {
        library: dir.path().join("missing"),
        user_dir: dir.path().to_path_buf(),
        ocr: None,
        resources: vec![],
        locks: vec![],
    };
    assert!(matches!(
        launcher().launch(&spec),
        Err(Error::Call(CallError::Core(_)))
    ));
}

#[test]
#[ignore = "need installed MaaCore"]
fn run_twice() {
    if std::env::var_os("SKIP_CORE_TEST").is_some() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut slot = WorkerSlot::new(launcher());
    let worker = slot.ensure(&spec(dir.path())).unwrap();
    let options = InstanceOptions {
        client_type: Some(ClientType::Official),
        ..Default::default()
    };
    worker.create_instance(options.clone()).unwrap();

    assert!(!worker.connected().unwrap());
    assert!(matches!(
        worker.append_task(TaskType::StartUp, json!({"client_type": "Unknown"})),
        Err(Error::Call(CallError::Core(_)))
    ));

    let start_up = json!({"client_type": "Official"});
    let first = worker
        .append_task(TaskType::StartUp, start_up.clone())
        .unwrap();
    worker.start().unwrap();
    wait_for_start(worker, first);
    assert!(matches!(
        worker.create_instance(options),
        Err(Error::Call(CallError::Busy))
    ));

    // Starting again must never revive the stopped task instead of running the new one.
    worker.stop().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let second = loop {
        let id = worker
            .append_task(TaskType::StartUp, start_up.clone())
            .unwrap();
        match worker.start() {
            Ok(()) => break id,
            Err(Error::Call(CallError::Busy)) => worker.stop().unwrap(),
            Err(error) => panic!("{error}"),
        }
        assert!(Instant::now() < deadline, "the first task did not stop");
        std::thread::sleep(Duration::from_millis(50));
    };
    wait_for_start(worker, second);

    assert!(matches!(slot.release(), Err(Error::Call(CallError::Busy))));
}

#[cfg(unix)]
#[test]
#[ignore = "need installed MaaCore"]
fn give_up_connecting() {
    use std::{fs, os::unix::fs::PermissionsExt};

    if std::env::var_os("SKIP_CORE_TEST").is_some() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    fs::write(&adb, "#!/bin/sh\nsleep 5\n").unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o755)).unwrap();

    let mut worker = launcher().launch(&spec(dir.path())).unwrap();
    worker.create_instance(InstanceOptions::default()).unwrap();

    let start = Instant::now();
    worker
        .connect(maa_worker::Connection {
            adb_path: adb.to_str().unwrap().to_owned(),
            address: "127.0.0.1:1".to_owned(),
            config: "General".to_owned(),
        })
        .unwrap();
    assert!(!worker.connected().unwrap());
    drop(worker);
    assert!(start.elapsed() < Duration::from_secs(3));
}
