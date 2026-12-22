use serde_json::json;

use super::*;
use crate::{
    Outcome, RunState, TaskState,
    testing::{Fake, limits, spec},
};

const LONG: Duration = Duration::from_secs(60);

fn daemon(fake: &Fake, idle_timeout: Duration) -> Daemon<Fake> {
    fake.world().env_running = true;
    let options = Options {
        lock_dir: "".into(),
        idle_timeout,
    };
    Daemon::with_backend(fake.clone(), options, limits())
}

fn task(action: &str) -> TaskPlan {
    serde_json::from_value(json!({
        "task_type": "Fight",
        "params": { "name": action, "do": action },
    }))
    .unwrap()
}

fn plan(action: &str) -> RunPlan {
    RunPlan {
        start_env: true,
        sessions: vec![SessionPlan {
            name: None,
            setup: None,
            tasks: vec![task(action)],
        }],
        finish: crate::Finish::KeepRunning,
    }
}

fn wait_until(condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out");
        thread::sleep(Duration::from_millis(1));
    }
}

fn wait_for_end(daemon: &Daemon<Fake>, id: RunId) -> Outcome {
    let (status, events) = daemon.subscribe(id).unwrap();
    if !status.state.is_finished() {
        events.iter().for_each(drop);
    }
    match daemon.status(id).unwrap().state {
        RunState::Finished(outcome) => outcome,
        state => panic!("still {state:?}"),
    }
}

fn submit(daemon: &Daemon<Fake>, action: &str) -> RunId {
    let id = RunId::random();
    daemon
        .submit(id, Target::Spec(spec().into()), plan(action))
        .unwrap();
    id
}

fn wait_for_task(daemon: &Daemon<Fake>, id: RunId) {
    wait_until(|| daemon.status(id).unwrap().sessions[0].tasks[0].state == TaskState::Running);
}

#[test]
fn single_task_needs_an_idle_device() {
    let fake = Fake::default();
    let daemon = daemon(&fake, LONG);
    let device = daemon.open(spec(), false).unwrap();
    let first = RunId::random();
    daemon.run_task(first, device, task("hang")).unwrap();
    wait_for_task(&daemon, first);

    let busy = |result| matches!(result, Err(RequestError::Busy));
    assert!(busy(daemon.run_task(
        RunId::random(),
        device,
        task("succeed")
    )));
    assert!(busy(daemon.click(device, 1, 2)));
    assert!(busy(daemon.stop_env(device)));
    assert!(busy(daemon.release_idle()));
    assert!(daemon.devices().unwrap()[0].busy);
    assert_eq!(daemon.screenshot(device).unwrap(), b"image");

    daemon.cancel(first).unwrap();
    assert_eq!(wait_for_end(&daemon, first), Outcome::Cancelled);
    assert!(!daemon.devices().unwrap()[0].busy);
    daemon.click(device, 1, 2).unwrap();
    assert!(matches!(
        daemon.run_task(first, device, task("succeed")),
        Err(RequestError::DuplicateRun(_))
    ));
}

#[test]
fn device_is_idle_when_a_result_arrives() {
    let daemon = daemon(&Fake::default(), LONG);
    let device = daemon.open(spec(), false).unwrap();
    for _ in 0..200 {
        daemon.click(device, 1, 2).unwrap();
        let run = RunId::random();
        daemon.run_task(run, device, task("succeed")).unwrap();
        wait_for_end(&daemon, run);
    }
}

#[test]
fn plans_wait_for_each_other() {
    let fake = Fake::default();
    let daemon = daemon(&fake, LONG);
    let first = submit(&daemon, "hang");
    let second = submit(&daemon, "fail");
    let third = submit(&daemon, "succeed");
    wait_for_task(&daemon, first);
    assert_eq!(daemon.status(second).unwrap().state, RunState::Queued);

    // It leaves the queue at once.
    daemon.cancel(second).unwrap();
    assert_eq!(
        daemon.status(second).unwrap().state,
        RunState::Finished(Outcome::Cancelled)
    );
    assert_eq!(daemon.status(third).unwrap().state, RunState::Queued);

    daemon.cancel(first).unwrap();
    assert_eq!(wait_for_end(&daemon, third), Outcome::Succeeded);
    assert_eq!(fake.take_log(), [
        "launch",
        "create",
        "connect device",
        "hang",
        "succeed"
    ]);
    // A plan with its own spec does not open the device for others.
    assert_eq!(daemon.devices().unwrap(), []);
    assert_eq!(daemon.runs().unwrap().len(), 3);
}

#[test]
fn idle_device_is_closed() {
    let fake = Fake::default();
    let daemon = daemon(&fake, Duration::from_millis(20));
    let mut kept = spec();
    kept.profile = Some("kept".to_owned());
    let kept = daemon.open(kept, true).unwrap();
    let device = daemon.open(spec(), false).unwrap();
    daemon.screenshot(device).unwrap();

    wait_until(|| daemon.devices().unwrap().len() == 1);
    assert_eq!(fake.take_log().last().unwrap(), "shutdown");
    assert_eq!(daemon.devices().unwrap()[0].id, kept);
    assert!(matches!(
        daemon.screenshot(device),
        Err(RequestError::UnknownDevice(_))
    ));

    // The worker starts again when it is needed.
    daemon.screenshot(kept).unwrap();
    assert_eq!(fake.take_log()[0], "launch");
}

#[test]
fn device_never_used_is_closed() {
    let daemon = daemon(&Fake::default(), Duration::from_millis(5));
    daemon.open(spec(), false).unwrap();
    wait_until(|| daemon.devices().unwrap().is_empty());
}

#[test]
fn open_the_same_device_again() {
    let daemon = daemon(&Fake::default(), LONG);
    let mut other = spec();
    other.profile = Some("other".to_owned());

    let first = daemon.open(spec(), true).unwrap();
    let other = daemon.open(other, false).unwrap();
    assert_eq!(daemon.open(spec(), false).unwrap(), first);
    let devices = daemon.devices().unwrap();
    assert_eq!(devices.iter().map(|info| info.id).collect::<Vec<_>>(), [
        other, first
    ]);
    assert!(devices[1].keep);

    daemon.close(first).unwrap();
    assert!(matches!(
        daemon.close(first),
        Err(RequestError::UnknownDevice(id)) if id == first
    ));
}

#[test]
fn release_idle_workers() {
    let fake = Fake::default();
    let daemon = daemon(&fake, LONG);
    let run = submit(&daemon, "succeed");
    wait_for_end(&daemon, run);
    daemon.release_idle().unwrap();
    assert_eq!(fake.take_log().last().unwrap(), "shutdown");
    daemon.release_idle().unwrap();
}

#[test]
fn dropping_the_daemon_stops_everything() {
    let fake = Fake::default();
    let daemon = daemon(&fake, LONG);
    let running = submit(&daemon, "hang");
    submit(&daemon, "succeed");
    wait_for_task(&daemon, running);
    let (_, events) = daemon.subscribe(running).unwrap();

    drop(daemon);
    let last = events.iter().last().unwrap();
    assert_eq!(
        last.body,
        crate::EventBody::Run(RunState::Finished(Outcome::Cancelled))
    );
    assert_eq!(fake.take_log(), [
        "launch",
        "create",
        "connect device",
        "hang",
        "shutdown"
    ]);
}

#[test]
fn panic_does_not_block_clients() {
    let fake = Fake::default();
    let daemon = daemon(&fake, LONG);
    let first = submit(&daemon, "hang");
    let second = submit(&daemon, "panic");
    let third = submit(&daemon, "succeed");
    daemon.cancel(first).unwrap();
    assert_eq!(wait_for_end(&daemon, second), Outcome::Unknown);
    assert_eq!(wait_for_end(&daemon, third), Outcome::Failed);

    let next = submit(&daemon, "succeed");
    assert_eq!(wait_for_end(&daemon, next), Outcome::Succeeded);
}

#[test]
fn old_runs_are_forgotten() {
    let daemon = daemon(&Fake::default(), LONG);
    let first = submit(&daemon, "succeed");
    let mut last = first;
    for _ in 0..FINISHED_RUNS {
        wait_for_end(&daemon, last);
        last = submit(&daemon, "succeed");
    }
    assert!(matches!(
        daemon.status(first),
        Err(RequestError::UnknownRun(_))
    ));
    assert_eq!(daemon.runs().unwrap().len(), FINISHED_RUNS);
}

#[test]
fn key_of_a_device() {
    let key = |address: &str| {
        DeviceKey::of(&ConnectionPlan::Adb {
            adb_path: "adb".to_owned(),
            address: address.to_owned(),
            config: String::new(),
        })
    };
    assert_eq!(key("emulator-5554"), key("127.0.0.1:5555"));
    assert_eq!(key("localhost:5555"), key("127.0.0.1:5555"));
    assert_ne!(key("127.0.0.1:5557"), key("127.0.0.1:5555"));
    assert_eq!(key("emulator-x"), DeviceKey("adb-emulator-x".to_owned()));

    // File systems may ignore the case.
    assert_eq!(key("a:1").file_name(), "adb-a%3A1.lock");
    assert_eq!(key("A_1").file_name(), "adb-%41%5F1.lock");
}
