//! A fake MaaCore and environment. The `do` parameter of a task decides what happens to it.

use std::{
    collections::VecDeque,
    io,
    path::Path,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use maa_types::{
    MessageKind, TaskType,
    primitive::{AsstAsyncCallId, AsstTaskId},
};
use maa_worker::{
    CallError, Callback, Connection, CoreSpec, Error as WorkerError, InstanceOptions,
};
use serde_json::{Map, Value, json};

use crate::{
    DeviceSpec,
    env::EnvError,
    executor::{Backend, Core, Env, Limits},
    run::Run,
};

#[derive(Default)]
pub(crate) struct World {
    /// Everything that was done to the device, the environment and the worker.
    log: Vec<String>,
    callbacks: VecDeque<Callback>,
    tasks: Vec<(AsstTaskId, Value)>,
    last_task: AsstTaskId,
    last_call: AsstAsyncCallId,
    running: bool,
    dead: bool,
    /// Attempts to lock the device that fail because of another process.
    pub locked: usize,
    pub env_running: bool,
    /// Cancel the run while the environment starts.
    pub cancel_start: bool,
    pub device_gone: bool,
    pub refuse_connection: bool,
    pub ignore_stop: bool,
    pub reports: Vec<Value>,
    /// Cancelled as soon as a task is running.
    pub cancel: Option<Arc<Run>>,
}

#[derive(Clone, Default)]
pub(crate) struct Fake(Arc<Mutex<World>>);

impl Fake {
    pub fn world(&self) -> MutexGuard<'_, World> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn take_log(&self) -> Vec<String> {
        std::mem::take(&mut self.world().log)
    }
}

impl World {
    fn log(&mut self, entry: impl Into<String>) {
        self.log.push(entry.into());
    }

    fn callback(&mut self, kind: MessageKind, details: Value) {
        self.callbacks.push_back(Callback { kind, details });
    }

    fn call(&mut self, ok: bool) -> AsstAsyncCallId {
        self.last_call += 1;
        let id = self.last_call;
        self.callback(
            MessageKind::AsyncCallInfo,
            json!({ "async_call_id": id, "details": { "ret": ok } }),
        );
        id
    }

    fn end_task(&mut self, id: AsstTaskId, kind: MessageKind) {
        self.callback(kind, json!({ "taskid": id }));
    }
}

impl Core for Fake {
    fn is_alive(&mut self) -> bool {
        !self.world().dead
    }

    fn lock_device(&mut self, path: &Path) -> Result<bool, WorkerError> {
        assert_eq!(path.extension().unwrap(), "lock");
        let mut world = self.world();
        let locked = world.locked > 0;
        world.locked = world.locked.saturating_sub(1);
        Ok(!locked)
    }

    fn create_instance(&mut self, _: InstanceOptions) -> Result<(), WorkerError> {
        let mut world = self.world();
        world.last_task = 0;
        world.log("create");
        Ok(())
    }

    fn append_task(
        &mut self,
        task_type: TaskType,
        params: Map<String, Value>,
    ) -> Result<AsstTaskId, WorkerError> {
        let mut world = self.world();
        if params.get("do") == Some(&json!("invalid")) {
            return Err(CallError::Core("invalid".to_owned()).into());
        }
        world.last_task += 1;
        let id = world.last_task;
        let mut params = Value::Object(params);
        params["type"] = task_type.to_str().into();
        world.tasks.push((id, params));
        Ok(id)
    }

    fn connect(&mut self, connection: Connection) -> Result<AsstAsyncCallId, WorkerError> {
        let mut world = self.world();
        world.log(format!("connect {}", connection.address));
        let ok = !world.refuse_connection;
        world.device_gone = false;
        Ok(world.call(ok))
    }

    fn screencap(&mut self) -> Result<AsstAsyncCallId, WorkerError> {
        let mut world = self.world();
        let ok = !world.device_gone;
        Ok(world.call(ok))
    }

    fn click(&mut self, x: i32, y: i32) -> Result<AsstAsyncCallId, WorkerError> {
        let mut world = self.world();
        world.log(format!("click {x} {y}"));
        Ok(world.call(true))
    }

    fn image(&mut self) -> Result<Option<Vec<u8>>, WorkerError> {
        Ok(Some(b"image".to_vec()))
    }

    fn start(&mut self) -> Result<(), WorkerError> {
        use MessageKind::*;

        let mut world = self.world();
        world.running = true;
        let tasks = std::mem::take(&mut world.tasks);
        let last = tasks.last().expect("tasks").0;
        for (id, params) in tasks {
            let name = params["name"].as_str().or(params["type"].as_str()).unwrap();
            world.log(name);
            let action = params["do"].as_str().unwrap_or("succeed");
            if action == "nothing" {
                return Ok(());
            }
            if action == "reconnect" {
                world.callback(ConnectionInfo, json!({ "what": "Reconnecting" }));
            }
            world.end_task(id, TaskChainStart);
            match action {
                "succeed" | "reconnect" => world.end_task(id, TaskChainCompleted),
                "fail" => world.end_task(id, TaskChainError),
                "report" => {
                    world.callback(ReportRequest, json!({ "taskid": id }));
                    world.end_task(id, TaskChainCompleted);
                }
                "disconnect" => {
                    world.device_gone = true;
                    world.callback(ConnectionInfo, json!({ "what": "Disconnect" }));
                    world.end_task(id, TaskChainError);
                }
                "disconnect and succeed" => {
                    world.device_gone = true;
                    world.callback(ConnectionInfo, json!({ "what": "Disconnect" }));
                    world.end_task(id, TaskChainCompleted);
                }
                "go offline" => {
                    world.callback(
                        SubTaskStart,
                        json!({ "taskid": id, "details": { "task": "OfflineConfirm" } }),
                    );
                    world.tasks = vec![(id, params)];
                    return Ok(());
                }
                "hang" => {
                    world.tasks = vec![(id, params)];
                    return Ok(());
                }
                "panic" => panic!("requested by the test"),
                "crash" => {
                    world.dead = true;
                    return Ok(());
                }
                _ => panic!("unknown action {action}"),
            }
        }
        world.end_task(last, AllTasksCompleted);
        world.running = false;
        Ok(())
    }

    fn stop(&mut self) -> Result<(), WorkerError> {
        let mut world = self.world();
        if world.ignore_stop {
            return Ok(());
        }
        let tasks = std::mem::take(&mut world.tasks);
        if world.running
            && let Some((id, _)) = tasks.first()
        {
            world.end_task(*id, MessageKind::TaskChainStopped);
        }
        world.running = false;
        Ok(())
    }

    fn running(&mut self) -> Result<bool, WorkerError> {
        Ok(self.world().running)
    }

    fn next_callback(&mut self, _: Duration) -> Result<Option<Callback>, WorkerError> {
        let mut world = self.world();
        match world.callbacks.pop_front() {
            None if world.dead => Err(WorkerError::Io(io::ErrorKind::BrokenPipe.into())),
            callback => Ok(callback),
        }
    }
}

impl Env for Fake {
    fn ensure_running(&self, start: bool, cancelled: &AtomicBool) -> Result<bool, EnvError> {
        let mut world = self.world();
        if world.cancel_start {
            cancelled.store(true, Ordering::Relaxed);
            return Err(EnvError::Cancelled);
        }
        if world.env_running {
            Ok(false)
        } else if start {
            world.env_running = true;
            world.log("start env");
            Ok(true)
        } else {
            Err(EnvError::NotRunning("The environment".to_owned()))
        }
    }

    fn connection(&self) -> Result<Connection, EnvError> {
        Ok(Connection {
            adb_path: "adb".to_owned(),
            address: "device".to_owned(),
            config: "General".to_owned(),
        })
    }

    fn stop(&self) -> Result<(), EnvError> {
        let mut world = self.world();
        world.env_running = false;
        world.log("stop env");
        Ok(())
    }
}

impl Backend for Fake {
    type Core = Self;
    type Env = Self;

    fn launch(&self, _: &CoreSpec) -> Result<Self, WorkerError> {
        let mut world = self.world();
        world.dead = false;
        world.running = false;
        world.tasks.clear();
        world.callbacks.clear();
        world.log("launch");
        drop(world);
        Ok(self.clone())
    }

    fn environment(&self, _: &DeviceSpec) -> Self {
        self.clone()
    }

    fn report(&self, details: Value) {
        self.world().reports.push(details);
    }

    fn shutdown(&self, _: Self) {
        self.world().log("shutdown");
    }
}

pub(crate) fn limits() -> Limits {
    Limits {
        poll: Duration::from_millis(1),
        retry_lock: Duration::from_millis(1),
        connect: Duration::from_millis(100),
        call: Duration::from_millis(100),
        stop: Duration::from_millis(20),
    }
}

pub(crate) fn spec() -> DeviceSpec {
    serde_json::from_value(json!({
        "core": { "library": "core", "user_dir": "state", "ocr": null, "resources": [] },
        "connection": { "Waydroid": { "adb_path": "adb", "config": "Waydroid" } },
    }))
    .unwrap()
}
