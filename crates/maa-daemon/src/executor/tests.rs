use std::sync::Arc;

use serde_json::{Value, json};

use super::*;
use crate::{
    Outcome, RunStatus, RunTracker,
    testing::{Fake, limits, spec},
};

fn executor(fake: &Fake) -> Executor<Fake> {
    let world = fake.clone();
    Executor::new(fake.clone(), limits(), "device.lock".into(), move |_| {
        if let Some(run) = &world.world().cancel {
            run.cancel();
        }
    })
}

fn session(name: &str, setup: &str, task: &str) -> Value {
    json!({
        "setup": { "task_type": "StartUp", "params": { "name": format!("login {name}"), "do": setup } },
        "tasks": [
            { "task_type": "Fight", "params": { "name": format!("fight {name}"), "do": task } },
            { "task_type": "Mall", "params": { "name": format!("mall {name}") } },
        ],
    })
}

fn plan(sessions: &[Value], finish: &str) -> RunPlan {
    serde_json::from_value(json!({ "sessions": sessions, "finish": finish })).unwrap()
}

fn execute(executor: &mut Executor<Fake>, plan: &RunPlan) -> RunStatus {
    let run = Run::new(RunTracker::new(plan));
    executor.execute(&spec(), plan, true, &run);
    run.finish();
    run.status()
}

/// Execute a plan that is cancelled as soon as a task is running.
fn execute_cancelled(executor: &mut Executor<Fake>, plan: &RunPlan) -> RunStatus {
    let run = Arc::new(Run::new(RunTracker::new(plan)));
    executor.backend.world().cancel = Some(Arc::clone(&run));
    executor.execute(&spec(), plan, true, &run);
    run.finish();
    executor.backend.world().cancel = None;
    run.status()
}

fn outcome(status: &RunStatus) -> Outcome {
    match status.state {
        RunState::Finished(outcome) => outcome,
        state => panic!("still {state:?}"),
    }
}

/// The states of the setup and the tasks of a session.
fn states(status: &RunStatus, session: usize) -> Vec<TaskState> {
    let session = &status.sessions[session];
    let setup = session.setup.iter();
    setup.chain(&session.tasks).map(|task| task.state).collect()
}

#[test]
fn accounts_run_in_order_and_the_game_is_closed_once() {
    let fake = Fake::default();
    let mut executor = executor(&fake);
    let plan = plan(
        &[
            session("a", "succeed", "report"),
            session("b", "succeed", "succeed"),
        ],
        "CloseGame",
    );

    let status = execute(&mut executor, &plan);
    assert_eq!(outcome(&status), Outcome::Succeeded, "{status:?}");
    assert_eq!(fake.take_log(), [
        "launch",
        "create",
        "start env",
        "connect device",
        "login a",
        "fight a",
        "mall a",
        "login b",
        "fight b",
        "mall b",
        "CloseDown",
    ]);
    assert_eq!(fake.world().reports.len(), 1);
}

#[test]
fn failed_login_skips_only_its_session() {
    let fake = Fake::default();
    let plan = plan(
        &[
            session("a", "fail", "succeed"),
            session("b", "succeed", "fail"),
        ],
        "KeepRunning",
    );

    let status = execute(&mut executor(&fake), &plan);
    use TaskState::*;
    assert_eq!(outcome(&status), Outcome::Failed);
    assert_eq!(states(&status, 0), [Failed, Skipped, Skipped]);
    assert_eq!(states(&status, 1), [Succeeded, Failed, Succeeded]);
    assert_eq!(status.errors, [""; 0]);
}

#[test]
fn invalid_parameters_are_found_before_touching_the_device() {
    let fake = Fake::default();
    let mut executor = executor(&fake);
    let bad = plan(
        &[
            session("a", "succeed", "succeed"),
            session("b", "succeed", "invalid"),
        ],
        "StopEnv",
    );

    let status = execute(&mut executor, &bad);
    assert_eq!(outcome(&status), Outcome::Failed);
    assert_eq!(status.errors, [
        "Invalid parameters for task 1 (Fight) of session 2: invalid"
    ]);
    assert_eq!(fake.take_log(), ["launch", "create"]);

    // The tasks that were added for the check must not run later.
    let good = plan(&[session("c", "succeed", "succeed")], "KeepRunning");
    assert_eq!(outcome(&execute(&mut executor, &good)), Outcome::Succeeded);
    assert_eq!(fake.take_log(), [
        "start env",
        "connect device",
        "login c",
        "fight c",
        "mall c"
    ]);
}

#[test]
fn cancelling_keeps_everything_running() {
    let fake = Fake::default();
    let plan = plan(
        &[
            session("a", "succeed", "hang"),
            session("b", "succeed", "succeed"),
        ],
        "StopEnv",
    );

    let status = execute_cancelled(&mut executor(&fake), &plan);
    use TaskState::*;
    assert_eq!(outcome(&status), Outcome::Cancelled);
    assert_eq!(states(&status, 1), [Skipped; 3]);
    assert_eq!(status.finish.unwrap().state, Skipped);
    assert_eq!(status.errors, [""; 0]);
    assert!(fake.world().env_running);
}

#[test]
fn running_task_is_stopped_when_cancelled() {
    let fake = Fake::default();
    let mut executor = executor(&fake);
    let plan = plan(&[session("a", "hang", "succeed")], "CloseGame");

    let status = execute_cancelled(&mut executor, &plan);
    use TaskState::*;
    assert_eq!(states(&status, 0), [Stopped, Skipped, Skipped]);

    // The worker has stopped properly and can be used again.
    fake.take_log();
    execute(&mut executor, &plan_of("succeed"));
    assert_eq!(fake.take_log(), ["Fight"]);
}

fn plan_of(action: &str) -> RunPlan {
    let task = json!({ "task_type": "Fight", "params": { "do": action } });
    plan(&[json!({ "tasks": [task] })], "KeepRunning")
}

#[test]
fn stopped_before_the_first_task_began() {
    let fake = Fake::default();
    let status = execute_cancelled(&mut executor(&fake), &plan_of("nothing"));
    assert_eq!(outcome(&status), Outcome::Cancelled);
    assert_eq!(states(&status, 0), [TaskState::Skipped]);
}

#[test]
fn lost_connection_ends_the_run_but_not_the_cleanup() {
    let fake = Fake::default();
    let plan = plan(
        &[
            session("a", "succeed", "disconnect"),
            session("b", "succeed", "succeed"),
        ],
        "StopEnvIfStarted",
    );

    let status = execute(&mut executor(&fake), &plan);
    assert_eq!(outcome(&status), Outcome::Failed);
    assert_eq!(states(&status, 1), [TaskState::Skipped; 3]);
    assert_eq!(status.errors, ["Lost the connection to the device"]);
    assert_eq!(status.finish.unwrap().state, TaskState::Succeeded);
    assert!(!fake.world().env_running);
}

#[test]
fn closing_the_game_may_close_the_connection() {
    let fake = Fake::default();
    let status = execute(&mut executor(&fake), &plan_of("disconnect and succeed"));
    assert_eq!(outcome(&status), Outcome::Succeeded, "{status:?}");
}

#[test]
fn environment_that_was_running_is_kept() {
    let fake = Fake::default();
    fake.world().env_running = true;
    let plan = plan(&[session("a", "succeed", "succeed")], "StopEnvIfStarted");

    let status = execute(&mut executor(&fake), &plan);
    assert_eq!(outcome(&status), Outcome::Succeeded);
    assert_eq!(fake.take_log().last().unwrap(), "CloseDown");
}

#[test]
fn environment_is_stopped_if_the_device_cannot_be_connected() {
    let fake = Fake::default();
    fake.world().refuse_connection = true;
    let plan = plan(&[session("a", "succeed", "succeed")], "StopEnvIfStarted");

    let status = execute(&mut executor(&fake), &plan);
    assert_eq!(status.errors, ["Failed to connect to device"]);
    assert_eq!(fake.take_log().last().unwrap(), "stop env");
}

#[test]
fn environment_must_run_if_it_may_not_be_started() {
    let fake = Fake::default();
    let mut plan = plan(&[session("a", "succeed", "succeed")], "CloseGame");
    plan.start_env = false;

    let status = execute(&mut executor(&fake), &plan);
    assert_eq!(status.errors, ["The environment is not running"]);
    assert_eq!(states(&status, 0), [TaskState::Skipped; 3]);
    assert_eq!(status.finish.unwrap().state, TaskState::Skipped);
}

#[test]
fn cancelled_while_the_environment_starts() {
    let fake = Fake::default();
    fake.world().cancel_start = true;
    let status = execute(&mut executor(&fake), &plan_of("succeed"));
    assert_eq!(outcome(&status), Outcome::Cancelled);
    assert_eq!(status.errors, [""; 0]);
}

#[test]
fn closing_a_game_that_is_not_running() {
    let fake = Fake::default();
    let mut close = plan(
        &[json!({ "tasks": [{ "task_type": "CloseDown" }] })],
        "KeepRunning",
    );
    close.start_env = false;
    let status = execute(&mut executor(&fake), &close);
    assert_eq!(outcome(&status), Outcome::Succeeded);
    assert_eq!(fake.take_log(), ["launch", "create"]);
}

#[test]
fn nothing_is_requested_while_reconnecting() {
    // The fake cancels the run when it gets a chance to serve requests.
    let fake = Fake::default();
    let status = execute_cancelled(&mut executor(&fake), &plan_of("reconnect"));
    assert_eq!(outcome(&status), Outcome::Succeeded);
}

#[test]
fn connection_is_reused_while_it_works() {
    let fake = Fake::default();
    let mut executor = executor(&fake);
    execute(&mut executor, &plan_of("succeed"));
    fake.take_log();

    execute(&mut executor, &plan_of("succeed"));
    assert_eq!(fake.take_log(), ["Fight"]);

    fake.world().device_gone = true;
    execute(&mut executor, &plan_of("succeed"));
    assert_eq!(fake.take_log(), ["connect device", "Fight"]);

    let mut other = spec();
    other.instance.kill_adb_on_exit = Some(true);
    let plan = plan_of("succeed");
    executor.execute(&other, &plan, true, &Run::new(RunTracker::new(&plan)));
    assert_eq!(fake.take_log(), ["create", "connect device", "Fight"]);

    other.core.library = "other".into();
    executor.execute(&other, &plan, true, &Run::new(RunTracker::new(&plan)));
    assert_eq!(fake.take_log(), [
        "shutdown",
        "launch",
        "create",
        "connect device",
        "Fight"
    ]);
}

#[test]
fn offline_game_stops_the_run_if_requested() {
    let fake = Fake::default();
    let mut spec = spec();
    spec.auto_reconnect = false;
    let plan = plan(&[session("a", "succeed", "go offline")], "CloseGame");
    let run = Run::new(RunTracker::new(&plan));
    executor(&fake).execute(&spec, &plan, true, &run);

    let status = run.status();
    use TaskState::*;
    assert_eq!(states(&status, 0), [Succeeded, Stopped, Skipped]);
    assert_eq!(status.errors, ["The game went offline"]);
    assert_eq!(status.finish.unwrap().state, Succeeded);
}

#[test]
fn device_used_by_another_process() {
    let fake = Fake::default();
    let mut executor = executor(&fake);
    let plan = plan_of("succeed");
    fake.world().locked = 1;
    let run = Run::new(RunTracker::single_task());
    executor.execute(&spec(), &plan, false, &run);
    assert_eq!(run.status().errors, [
        "The device is used by another process"
    ]);

    fake.world().locked = 3;
    assert_eq!(outcome(&execute(&mut executor, &plan)), Outcome::Succeeded);
}

#[test]
fn dead_worker_is_replaced() {
    let fake = Fake::default();
    let mut executor = executor(&fake);

    let status = execute(&mut executor, &plan_of("crash"));
    assert_eq!(outcome(&status), Outcome::Unknown);
    assert_eq!(states(&status, 0), [TaskState::Unknown]);
    assert_eq!(status.errors.len(), 1);

    fake.take_log();
    execute(&mut executor, &plan_of("succeed"));
    assert_eq!(fake.take_log()[0], "launch");
}

#[test]
fn worker_that_does_not_stop_is_discarded() {
    let fake = Fake::default();
    fake.world().ignore_stop = true;
    let mut executor = executor(&fake);

    let status = execute_cancelled(&mut executor, &plan_of("hang"));
    assert_eq!(outcome(&status), Outcome::Cancelled);
    assert_eq!(states(&status, 0), [TaskState::Unknown]);
    assert!(executor.worker.is_none());
}

#[test]
fn single_calls() {
    let fake = Fake::default();
    let mut executor = executor(&fake);
    let cancelled = AtomicBool::new(false);

    // They never start the environment.
    assert!(matches!(
        executor.screenshot(&spec(), &cancelled),
        Err(ExecuteError::Env(EnvError::NotRunning(_)))
    ));
    executor.start_env(&spec(), &cancelled).unwrap();
    fake.take_log();

    assert_eq!(executor.screenshot(&spec(), &cancelled).unwrap(), b"image");
    executor.click(&spec(), 1, 2, &cancelled).unwrap();
    assert_eq!(fake.take_log(), ["connect device", "click 1 2"]);

    executor.stop_env_of(&spec(), &cancelled).unwrap();
    assert!(!executor.is_connected());
}
