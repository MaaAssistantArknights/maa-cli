//! Run `maa worker` with the installed MaaCore. No device is needed.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use maa_types::{
    ClientType, MessageKind, TaskType,
    primitive::{AsstAsyncCallId, AsstTaskId},
};
use maa_worker::{CallError, Callback, CoreSpec, Error, InstanceOptions, Launcher, Worker};
use serde_json::json;

fn launcher() -> Launcher {
    Launcher::new(env!("CARGO_BIN_EXE_maa"), ["worker".into()])
}

/// The directory of the installed MaaCore, `library` or `resource`.
fn installed(component: &str) -> PathBuf {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_maa"))
        .args(["dir", component])
        .output()
        .unwrap();
    assert!(output.status.success());
    PathBuf::from(String::from_utf8(output.stdout).unwrap().trim_end())
}

fn library() -> PathBuf {
    installed("library").join(maa_dirs::MAA_CORE_LIB)
}

fn spec(user_dir: &Path) -> CoreSpec {
    CoreSpec {
        library: library(),
        user_dir: user_dir.to_path_buf(),
        ocr: None,
        resources: vec![installed("resource").parent().unwrap().to_path_buf()],
        locks: vec![user_dir.join("core.lock")],
    }
}

fn wait_for(worker: &mut Worker, matches: impl Fn(&Callback) -> bool) -> Callback {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(callback) = worker.next_callback(Duration::from_secs(1)).unwrap()
            && matches(&callback)
        {
            return callback;
        }
        assert!(Instant::now() < deadline, "no matching callback");
    }
}

/// Wait until MaaCore reports the start of the given task
fn wait_for_start(worker: &mut Worker, id: AsstTaskId) {
    wait_for(worker, |callback| {
        callback.kind == MessageKind::TaskChainStart && callback.details["taskid"] == id
    });
}

/// Wait for the result of the given asynchronous call
fn succeeded(worker: &mut Worker, id: AsstAsyncCallId) -> bool {
    let callback = wait_for(worker, |callback| {
        callback.kind == MessageKind::AsyncCallInfo && callback.details["async_call_id"] == id
    });
    callback.details["details"]["ret"].as_bool().unwrap()
}

#[cfg(unix)]
fn write_adb(dir: &Path, script: &str) -> String {
    use std::{fs, os::unix::fs::PermissionsExt};

    let adb = dir.join("adb");
    fs::write(&adb, format!("#!/bin/sh\ncd '{}'\n{script}", dir.display())).unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o755)).unwrap();
    adb.to_str().unwrap().to_owned()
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
fn core_version() {
    if std::env::var_os("SKIP_CORE_TEST").is_some() {
        return;
    }
    assert!(!launcher().core_version(&library()).unwrap().is_empty());
}

#[test]
#[ignore = "need installed MaaCore"]
fn update_keeps_the_version_of_a_running_worker() {
    if std::env::var_os("SKIP_CORE_TEST").is_some() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let store = maa_snapshot::Store::<BTreeMap<String, String>>::new(dir.path().join("core"));
    let writer = store.writer().unwrap().unwrap();
    let publish = || {
        let staging = writer.stage().unwrap();
        writer.publish(staging, BTreeMap::new()).unwrap();
        store.acquire().unwrap().unwrap()
    };

    let version = publish();
    let path = version.path().to_path_buf();
    let worker = launcher()
        .launch(&CoreSpec {
            locks: vec![version.lock_path()],
            ..spec(dir.path())
        })
        .unwrap();
    drop(version);
    publish();
    writer.collect().unwrap();
    assert!(path.exists());

    worker.shutdown().unwrap();
    writer.collect().unwrap();
    assert!(!path.exists());
}

#[test]
#[ignore = "need installed MaaCore"]
fn run_twice() {
    if std::env::var_os("SKIP_CORE_TEST").is_some() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let worker = &mut launcher().launch(&spec(dir.path())).unwrap();
    let options = InstanceOptions {
        client_type: Some(ClientType::Official),
        ..Default::default()
    };
    worker.create_instance(options.clone()).unwrap();

    assert!(!worker.connected().unwrap());
    assert_eq!(worker.image().unwrap(), None);
    let screencap = worker.screencap().unwrap();
    assert!(!succeeded(worker, screencap));
    let click = worker.click(0, 0).unwrap();
    assert!(!succeeded(worker, click));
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
    assert!(matches!(
        worker.click(0, 0),
        Err(Error::Call(CallError::Busy))
    ));
    assert!(matches!(
        worker.append_task(TaskType::StartUp, start_up.clone()),
        Err(Error::Call(CallError::Busy))
    ));
    let screencap = worker.screencap().unwrap();
    assert!(!succeeded(worker, screencap));

    // The new task must neither revive the stopped one nor be removed together with it.
    worker.stop().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let second = loop {
        match worker.append_task(TaskType::StartUp, start_up.clone()) {
            Ok(id) => break id,
            Err(Error::Call(CallError::Busy)) => {}
            Err(error) => panic!("{error}"),
        }
        assert!(Instant::now() < deadline, "the first task did not stop");
        std::thread::sleep(Duration::from_millis(10));
    };
    worker.start().unwrap();
    wait_for_start(worker, second);
}

#[cfg(unix)]
#[test]
#[ignore = "need installed MaaCore"]
fn give_up_connecting() {
    if std::env::var_os("SKIP_CORE_TEST").is_some() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = |name| dir.path().join(name);
    let adb_path = write_adb(dir.path(), "touch started\nsleep 5\ntouch finished\n");

    let mut worker = launcher().launch(&spec(dir.path())).unwrap();
    worker.lock_device(path("device.lock")).unwrap();
    worker.create_instance(InstanceOptions::default()).unwrap();

    worker
        .connect(maa_worker::Connection {
            adb_path,
            address: "127.0.0.1:1".to_owned(),
            config: "General".to_owned(),
        })
        .unwrap();
    assert!(!worker.connected().unwrap());
    let deadline = Instant::now() + Duration::from_secs(4);
    while !path("started").exists() {
        assert!(Instant::now() < deadline, "adb was not started");
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(worker);

    // Adb survives the worker, but keeps none of its locks.
    for lock in ["device.lock", "core.lock"] {
        assert!(
            maa_worker::DeviceLock::try_acquire(path(lock))
                .unwrap()
                .is_some()
        );
    }
    assert!(!path("finished").exists());
}

#[cfg(unix)]
#[test]
#[ignore = "need installed MaaCore"]
fn screencap_and_click() {
    if std::env::var_os("SKIP_CORE_TEST").is_some() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let adb_path = write_adb(
        dir.path(),
        r#"case "$*" in
devices) printf '127.0.0.1:1\tdevice\n' ;;
connect*) echo connected ;;
*android_id) echo 0123456789abcdef ;;
*version.release) echo 11 ;;
*'wm size'*) printf '1920\n1080\n' ;;
*gzip*) gzip -1 < screen ;;
*'input tap'*) echo "$*" > click ;;
*) exit 1 ;;
esac
"#,
    );
    // Width, height, format and opaque pixels.
    let mut screen: Vec<u8> = [1920u32, 1080, 1].map(u32::to_le_bytes).concat();
    screen.resize(screen.len() + 1920 * 1080 * 4, 0xff);
    std::fs::write(dir.path().join("screen"), screen).unwrap();

    let mut worker = launcher().launch(&spec(dir.path())).unwrap();
    worker
        .create_instance(InstanceOptions {
            touch_mode: Some(maa_types::TouchMode::Adb),
            ..Default::default()
        })
        .unwrap();
    let connect = worker
        .connect(maa_worker::Connection {
            adb_path,
            address: "127.0.0.1:1".to_owned(),
            config: "General".to_owned(),
        })
        .unwrap();
    assert!(succeeded(&mut worker, connect));

    let screencap = worker.screencap().unwrap();
    assert!(succeeded(&mut worker, screencap));
    let image = worker.image().unwrap().unwrap();
    assert!(image.starts_with(b"\x89PNG\r\n\x1a\n"));
    // The size is at the start of the header chunk.
    assert_eq!(image[16..24], [1280u32, 720].map(u32::to_be_bytes).concat());

    let click = worker.click(640, 360).unwrap();
    assert!(succeeded(&mut worker, click));
    let click = std::fs::read_to_string(dir.path().join("click")).unwrap();
    assert!(click.ends_with("input tap 960 540\n"), "{click}");
}
