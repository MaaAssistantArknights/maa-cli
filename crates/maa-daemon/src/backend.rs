//! Connects the executor to the worker process, the environment and the statistics sites.

use std::{
    path::Path,
    sync::{Arc, Mutex, PoisonError, atomic::AtomicBool},
    time::Duration,
};

use log::{debug, warn};
use maa_types::{
    TaskType,
    primitive::{AsstAsyncCallId, AsstTaskId},
};
use maa_worker::{
    CallError, Callback, Connection, CoreSpec, Error as WorkerError, InstanceOptions, Launcher,
    Worker,
};
use serde_json::{Map, Value};

use crate::{
    Daemon, DeviceSpec, EnvError, Environment, Options, Reporter,
    executor::{Backend, Core, Env, Limits},
};

/// How long the last reports may delay the end of the process.
const REPORT_LIMIT: Duration = Duration::from_secs(10);

#[derive(Clone)]
pub struct System {
    launcher: Launcher,
    reports: Arc<Reports>,
}

/// Waits for the pending reports when it is dropped.
struct Reports(Mutex<Option<Reporter>>);

impl Drop for Reports {
    fn drop(&mut self) {
        let reporter = self.0.get_mut().unwrap_or_else(PoisonError::into_inner);
        if let Some(reporter) = reporter.take() {
            reporter.finish(REPORT_LIMIT);
        }
    }
}

impl Daemon {
    /// `launcher` starts the worker processes, and `agent` sends the reports.
    pub fn new(launcher: Launcher, agent: ureq::Agent, options: Options) -> Self {
        let reports = Reports(Mutex::new(Some(Reporter::new(agent))));
        let backend = System {
            launcher,
            reports: Arc::new(reports),
        };
        Self::with_backend(backend, options, Limits::default())
    }
}

impl Backend for System {
    type Core = Worker;
    type Env = Environment;

    fn launch(&self, spec: &CoreSpec) -> Result<Worker, WorkerError> {
        self.launcher.launch(spec)
    }

    fn shutdown(&self, worker: Worker) {
        let id = worker.id();
        // Whatever goes wrong here, the process is gone afterwards.
        match worker.shutdown() {
            Ok(()) => debug!("Released MaaCore worker {id}"),
            Err(error) => warn!("MaaCore worker {id} did not shut down normally: {error}"),
        }
    }

    fn environment(&self, spec: &DeviceSpec) -> Environment {
        Environment::new(spec)
    }

    fn report(&self, details: Value) {
        let reporter = self.reports.0.lock();
        if let Some(reporter) = &*reporter.unwrap_or_else(PoisonError::into_inner) {
            reporter.report(details);
        }
    }
}

impl Env for Environment {
    fn ensure_running(&self, start: bool, cancelled: &AtomicBool) -> Result<bool, EnvError> {
        self.ensure_running(start, cancelled)
    }

    fn connection(&self) -> Result<Connection, EnvError> {
        self.connection()
    }

    fn stop(&self) -> Result<(), EnvError> {
        self.stop()
    }
}

impl Core for Worker {
    fn is_alive(&mut self) -> bool {
        self.is_alive()
    }

    fn lock_device(&mut self, path: &Path) -> Result<bool, WorkerError> {
        match self.lock_device(path) {
            Ok(()) => Ok(true),
            Err(WorkerError::Call(CallError::DeviceInUse)) => Ok(false),
            Err(error) => Err(error),
        }
    }

    fn create_instance(&mut self, options: InstanceOptions) -> Result<(), WorkerError> {
        self.create_instance(options)
    }

    fn append_task(
        &mut self,
        task_type: TaskType,
        params: Map<String, Value>,
    ) -> Result<AsstTaskId, WorkerError> {
        self.append_task(task_type, Value::Object(params))
    }

    fn connect(&mut self, connection: Connection) -> Result<AsstAsyncCallId, WorkerError> {
        self.connect(connection)
    }

    fn screencap(&mut self) -> Result<AsstAsyncCallId, WorkerError> {
        self.screencap()
    }

    fn click(&mut self, x: i32, y: i32) -> Result<AsstAsyncCallId, WorkerError> {
        self.click(x, y)
    }

    fn image(&mut self) -> Result<Option<Vec<u8>>, WorkerError> {
        self.image()
    }

    fn start(&mut self) -> Result<(), WorkerError> {
        self.start()
    }

    fn stop(&mut self) -> Result<(), WorkerError> {
        self.stop()
    }

    fn running(&mut self) -> Result<bool, WorkerError> {
        self.running()
    }

    fn next_callback(&mut self, timeout: Duration) -> Result<Option<Callback>, WorkerError> {
        self.next_callback(timeout)
    }
}
