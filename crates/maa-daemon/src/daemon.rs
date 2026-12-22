//! Accepts requests from frontends and gives every device a thread that executes them in order.

use std::{
    collections::{HashMap, VecDeque},
    fmt,
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use maa_types::ClientType;
use serde::{Deserialize, Serialize};

use crate::{
    ConnectionPlan, DeviceId, DeviceSpec, Event, RunPlan, RunStatus, RunTracker, SessionPlan,
    TaskPlan,
    backend::System,
    executor::{Backend, ExecuteError, Executor, Limits},
    run::Run,
};

/// Finished runs that can still be queried.
const FINISHED_RUNS: usize = 100;

/// Chosen by the frontend, so that it can ask about a run even if the reply to its request is lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RunId(pub uuid::Uuid);

impl RunId {
    pub fn random() -> Self {
        Self(uuid::Uuid::new_v4())
    }
}

impl fmt::Display for RunId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Where to execute a plan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Target {
    Device(DeviceId),
    /// Used for this run only, without opening the device for others.
    Spec(Box<DeviceSpec>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: DeviceId,
    pub profile: Option<String>,
    pub connection: ConnectionPlan,
    pub client_type: Option<ClientType>,
    /// Whether it stays open until it is closed explicitly.
    pub keep: bool,
    pub busy: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunInfo {
    pub id: RunId,
    /// The connection is enough to tell the devices apart. A plan may contain accounts.
    pub connection: ConnectionPlan,
    pub profile: Option<String>,
    pub state: crate::RunState,
}

#[derive(Debug, thiserror::Error)]
pub enum RequestError {
    #[error("The device is busy")]
    Busy,
    #[error("No open device has the ID {0}")]
    UnknownDevice(DeviceId),
    #[error("The ID {0} already belongs to a different device, rename the profile of one of them")]
    IdCollision(DeviceId),
    #[error("There is no run {0}")]
    UnknownRun(RunId),
    #[error("The run {0} has already been submitted")]
    DuplicateRun(RunId),
    #[error("The daemon is shutting down")]
    Closing,
    #[error("The daemon failed unexpectedly, see its log")]
    Internal,
    #[error(transparent)]
    Execute(#[from] ExecuteError),
}

type Result<T, E = RequestError> = std::result::Result<T, E>;

#[derive(Clone, Debug)]
pub struct Options {
    /// Contains a lock file for each device. All daemons of a user must agree on it.
    pub lock_dir: PathBuf,
    /// How long a worker and its connection are kept without being used.
    pub idle_timeout: Duration,
}

/// Executes plans and single tasks on any number of devices.
///
/// Dropping it cancels all runs and waits until they have stopped.
pub struct Daemon<B: Backend = System> {
    shared: Arc<Shared<B>>,
}

struct Shared<B: Backend> {
    backend: B,
    options: Options,
    limits: Limits,
    closing: AtomicBool,
    state: Mutex<State<B>>,
}

struct State<B: Backend> {
    /// The most recently opened device is the last one.
    registrations: Vec<Registration>,
    devices: HashMap<DeviceKey, Device<B>>,
    /// In the order of submission.
    runs: VecDeque<SubmittedRun>,
}

struct Registration {
    id: DeviceId,
    spec: DeviceSpec,
    keep: bool,
}

struct SubmittedRun {
    id: RunId,
    key: DeviceKey,
    connection: ConnectionPlan,
    profile: Option<String>,
    run: Arc<Run>,
}

/// The queue of a device. Its thread executes the jobs and removes the device when it is idle.
struct Device<B: Backend> {
    jobs: VecDeque<Job<B>>,
    activity: Activity,
    /// Requests for the last frame of the current run.
    screenshots: Vec<ScreenshotRequest>,
    last_used: Instant,
    changed: Arc<Condvar>,
    thread: Option<JoinHandle<()>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Activity {
    Idle,
    Call,
    Run,
}

struct Job<B: Backend> {
    /// `None` if this is only a call.
    run: Option<RunId>,
    work: Work<B>,
}

type Work<B> = Box<dyn FnOnce(&mut Executor<B>, &AtomicBool) -> Reply + Send>;

/// Tells the clients about the result. This is only called once the device is idle again, so that
/// their next request does not fail because the device is still busy.
type Reply = Box<dyn FnOnce()>;

struct ScreenshotRequest {
    spec: DeviceSpec,
    reply: Sender<Result<Vec<u8>, ExecuteError>>,
}

impl<B: Backend> Device<B> {
    fn is_busy(&self) -> bool {
        self.activity != Activity::Idle || !self.jobs.is_empty()
    }

    fn push(&mut self, job: Job<B>) {
        self.jobs.push_back(job);
        self.changed.notify_one();
    }
}

impl ScreenshotRequest {
    fn into_job<B: Backend>(self) -> Job<B> {
        Job {
            run: None,
            work: Box::new(move |executor, closing| {
                reply(self.reply, executor.screenshot(&self.spec, closing))
            }),
        }
    }
}

impl<B: Backend> Daemon<B> {
    pub(crate) fn with_backend(backend: B, options: Options, limits: Limits) -> Self {
        Self {
            shared: Arc::new(Shared {
                backend,
                options,
                limits,
                closing: AtomicBool::new(false),
                state: Mutex::new(State {
                    registrations: Vec::new(),
                    devices: HashMap::new(),
                    runs: VecDeque::new(),
                }),
            }),
        }
    }

    /// Give a device an ID for later requests. Nothing is loaded or connected yet.
    ///
    /// Unless `keep` is set, the device is closed after it has not been used for some time.
    pub fn open(&self, spec: DeviceSpec, keep: bool) -> Result<DeviceId> {
        let id = spec.id();
        let mut state = self.lock()?;
        let previous = state
            .registrations
            .iter()
            .position(|registration| registration.id == id);
        let mut registration = Registration { id, spec, keep };
        if let Some(index) = previous {
            if state.registrations[index].spec != registration.spec {
                return Err(RequestError::IdCollision(id));
            }
            registration.keep |= state.registrations.remove(index).keep;
        }
        // Its thread closes the device again.
        self.device(&mut state, &registration.spec);
        state.registrations.push(registration);
        Ok(id)
    }

    /// Forget the ID of a device. Submitted runs are not affected.
    pub fn close(&self, id: DeviceId) -> Result<()> {
        let mut state = self.lock()?;
        let index = state
            .registrations
            .iter()
            .position(|registration| registration.id == id)
            .ok_or(RequestError::UnknownDevice(id))?;
        state.registrations.remove(index);
        Ok(())
    }

    /// All open devices, the most recently opened one last.
    pub fn devices(&self) -> Result<Vec<DeviceInfo>> {
        let state = self.lock()?;
        let info = |registration: &Registration| {
            let spec = &registration.spec;
            DeviceInfo {
                id: registration.id,
                profile: spec.profile.clone(),
                connection: spec.connection.clone(),
                client_type: spec.instance.client_type,
                keep: registration.keep,
                busy: state
                    .devices
                    .get(&DeviceKey::of(&spec.connection))
                    .is_some_and(Device::is_busy),
            }
        };
        Ok(state.registrations.iter().map(info).collect())
    }

    /// Execute a single task now, without starting the environment, logging in or cleaning up.
    ///
    /// Fails if the device is busy. Returns without waiting for the task.
    pub fn run_task(&self, id: RunId, device: DeviceId, task: TaskPlan) -> Result<()> {
        let mut state = self.lock()?;
        let spec = state.spec(device)?;
        if self.device(&mut state, &spec).is_busy() {
            return Err(RequestError::Busy);
        }
        let plan = RunPlan {
            start_env: false,
            sessions: vec![SessionPlan {
                name: None,
                setup: None,
                tasks: vec![task],
            }],
            finish: crate::Finish::KeepRunning,
        };
        self.enqueue(&mut state, id, spec, plan, false)
    }

    /// Execute a plan after everything that has been submitted for the same device before.
    ///
    /// Returns without waiting for the run.
    pub fn submit(&self, id: RunId, target: Target, plan: RunPlan) -> Result<()> {
        let mut state = self.lock()?;
        let spec = match target {
            Target::Device(device) => state.spec(device)?,
            Target::Spec(spec) => *spec,
        };
        self.enqueue(&mut state, id, spec, plan, true)
    }

    fn enqueue(
        &self,
        state: &mut State<B>,
        id: RunId,
        spec: DeviceSpec,
        plan: RunPlan,
        wait_for_device: bool,
    ) -> Result<()> {
        if state.runs.iter().any(|run| run.id == id) {
            return Err(RequestError::DuplicateRun(id));
        }
        let run = Arc::new(Run::new(RunTracker::new(&plan)));
        state.forget_old_runs();
        state.runs.push_back(SubmittedRun {
            id,
            key: DeviceKey::of(&spec.connection),
            connection: spec.connection.clone(),
            profile: spec.profile.clone(),
            run: Arc::clone(&run),
        });
        self.device(state, &spec).push(Job {
            run: Some(id),
            work: Box::new(move |executor, _| {
                executor.execute(&spec, &plan, wait_for_device, &run);
                Box::new(move || run.finish())
            }),
        });
        Ok(())
    }

    /// All runs that are queued or running, and the last finished ones.
    pub fn runs(&self) -> Result<Vec<RunInfo>> {
        let info = |run: &SubmittedRun| RunInfo {
            id: run.id,
            connection: run.connection.clone(),
            profile: run.profile.clone(),
            state: run.run.status().state,
        };
        Ok(self.lock()?.runs.iter().map(info).collect())
    }

    pub fn status(&self, id: RunId) -> Result<RunStatus> {
        Ok(self.lock()?.run(id)?.run.status())
    }

    /// Get the current status and all events after it. The channel is closed when the run has
    /// finished, or if the receiver falls too far behind. In that case, subscribe again.
    pub fn subscribe(&self, id: RunId) -> Result<(RunStatus, Receiver<Event>)> {
        Ok(self.lock()?.run(id)?.run.subscribe())
    }

    /// Ask a run to stop, or remove it from the queue. The game and the environment keep running.
    pub fn cancel(&self, id: RunId) -> Result<()> {
        let mut state = self.lock()?;
        let submitted = state.run(id)?;
        let (key, run) = (submitted.key.clone(), Arc::clone(&submitted.run));
        run.cancel();
        if let Some(device) = state.devices.get_mut(&key)
            && let Some(index) = device.jobs.iter().position(|job| job.run == Some(id))
        {
            device.jobs.remove(index);
            run.finish();
        }
        Ok(())
    }

    /// Get the screen as a PNG file: a new screenshot, or the last frame if a run is in progress.
    pub fn screenshot(&self, device: DeviceId) -> Result<Vec<u8>> {
        let (reply, result) = mpsc::channel();
        let mut state = self.lock()?;
        let spec = state.spec(device)?;
        let device = self.device(&mut state, &spec);
        let request = ScreenshotRequest { spec, reply };
        if device.activity == Activity::Run {
            device.screenshots.push(request);
        } else {
            device.push(request.into_job());
        }
        drop(state);
        receive(&result)
    }

    /// Fails if the device is busy.
    pub fn click(&self, device: DeviceId, x: i32, y: i32) -> Result<()> {
        self.call(device, move |executor, spec, closing| {
            executor.click(spec, x, y, closing)
        })
    }

    /// Start the environment if it is not running. Fails if the device is busy.
    pub fn start_env(&self, device: DeviceId) -> Result<()> {
        self.call(device, Executor::start_env)
    }

    /// Stop the environment if it is running. Fails if the device is busy.
    pub fn stop_env(&self, device: DeviceId) -> Result<()> {
        self.call(device, Executor::stop_env_of)
    }

    fn call(
        &self,
        device: DeviceId,
        call: impl FnOnce(&mut Executor<B>, &DeviceSpec, &AtomicBool) -> Result<(), ExecuteError>
        + Send
        + 'static,
    ) -> Result<()> {
        let (sender, result) = mpsc::channel();
        let mut state = self.lock()?;
        let spec = state.spec(device)?;
        let device = self.device(&mut state, &spec);
        if device.is_busy() {
            return Err(RequestError::Busy);
        }
        device.push(Job {
            run: None,
            work: Box::new(move |executor, closing| reply(sender, call(executor, &spec, closing))),
        });
        drop(state);
        receive(&result)
    }

    /// End all workers, so that the files they have loaded can be replaced.
    ///
    /// Fails if any device is busy.
    pub fn release_idle(&self) -> Result<()> {
        let mut state = self.lock()?;
        if state.devices.values().any(Device::is_busy) {
            return Err(RequestError::Busy);
        }
        let (reply, released) = mpsc::channel::<()>();
        for device in state.devices.values_mut() {
            let reply = reply.clone();
            device.push(Job {
                run: None,
                work: Box::new(move |executor, _| {
                    executor.release();
                    Box::new(move || drop(reply))
                }),
            });
        }
        drop(state);
        drop(reply);
        // Fails when the last worker has been released.
        let _ = released.recv();
        Ok(())
    }

    /// Cancel everything and refuse new requests. Returns without waiting.
    pub fn shut_down(&self) {
        let state = self.shared.state();
        self.shared.closing.store(true, Ordering::Relaxed);
        for run in &state.runs {
            run.run.cancel();
        }
        for device in state.devices.values() {
            device.changed.notify_one();
        }
    }

    fn lock(&self) -> Result<MutexGuard<'_, State<B>>> {
        let state = self.shared.state();
        if self.shared.closing.load(Ordering::Relaxed) {
            return Err(RequestError::Closing);
        }
        Ok(state)
    }

    /// Get the queue of a device, starting its thread if necessary.
    fn device<'a>(&self, state: &'a mut State<B>, spec: &DeviceSpec) -> &'a mut Device<B> {
        let key = DeviceKey::of(&spec.connection);
        let device = state.devices.entry(key.clone()).or_insert_with(|| {
            let shared = Arc::clone(&self.shared);
            Device {
                jobs: VecDeque::new(),
                activity: Activity::Idle,
                screenshots: Vec::new(),
                last_used: Instant::now(),
                changed: Arc::new(Condvar::new()),
                // It waits for the lock that the caller holds.
                thread: Some(thread::spawn(move || shared.run_device(&key))),
            }
        });
        device.last_used = Instant::now();
        device
    }
}

impl<B: Backend> Drop for Daemon<B> {
    fn drop(&mut self) {
        self.shut_down();
        let threads: Vec<_> = self
            .shared
            .state()
            .devices
            .values_mut()
            .filter_map(|device| device.thread.take())
            .collect();
        for thread in threads {
            // A panic has already been reported.
            let _ = thread.join();
        }
    }
}

impl<B: Backend> Shared<B> {
    fn state(&self) -> MutexGuard<'_, State<B>> {
        // No code that can panic runs between related changes.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn run_device(self: Arc<Self>, key: &DeviceKey) {
        let _cleanup = CleanUpAfterPanic { shared: &self, key };
        let lock = self.options.lock_dir.join(key.file_name());
        let (shared, screenshot_key) = (Arc::clone(&self), key.clone());
        let mut executor = Executor::new(self.backend.clone(), self.limits, lock, move |core| {
            let requests = shared
                .state()
                .devices
                .get_mut(&screenshot_key)
                .map(|device| std::mem::take(&mut device.screenshots))
                .unwrap_or_default();
            for request in requests {
                let _ = request.reply.send(crate::executor::last_frame(core));
            }
        });

        let mut state = self.state();
        loop {
            let closing = self.closing.load(Ordering::Relaxed);
            let Some(device) = state.devices.get_mut(key) else {
                return;
            };
            if let Some(job) = device.jobs.pop_front() {
                device.activity = if job.run.is_some() {
                    Activity::Run
                } else {
                    Activity::Call
                };
                drop(state);
                let reply = (job.work)(&mut executor, &self.closing);
                state = self.state();
                if let Some(device) = state.devices.get_mut(key) {
                    device.activity = Activity::Idle;
                    device.last_used = Instant::now();
                    // They came too late to get a frame of the run.
                    for request in std::mem::take(&mut device.screenshots) {
                        device.jobs.push_front(request.into_job());
                    }
                }
                reply();
                continue;
            }

            let idle = device.last_used.elapsed();
            if closing || idle >= self.options.idle_timeout {
                // Keep accepting jobs meanwhile: another thread could not lock the device before
                // this worker has ended.
                drop(state);
                executor.release();
                state = self.state();
                if state.devices.get(key).is_some_and(Device::is_busy) {
                    continue;
                }
                state.devices.remove(key);
                state.registrations.retain(|registration| {
                    registration.keep || DeviceKey::of(&registration.spec.connection) != *key
                });
                return;
            }

            let changed = Arc::clone(&device.changed);
            state = changed
                .wait_timeout(state, self.options.idle_timeout - idle)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

/// Keeps clients from waiting for a device whose thread is gone.
struct CleanUpAfterPanic<'a, B: Backend> {
    shared: &'a Shared<B>,
    key: &'a DeviceKey,
}

impl<B: Backend> Drop for CleanUpAfterPanic<'_, B> {
    fn drop(&mut self) {
        if !thread::panicking() {
            return;
        }
        let mut state = self.shared.state();
        // This also drops the waiting jobs, which ends the calls among them.
        state.devices.remove(self.key);
        for submitted in &state.runs {
            if submitted.key == *self.key && !submitted.run.is_finished() {
                let message = RequestError::Internal.to_string();
                submitted.run.update(|tracker| [tracker.add_error(message)]);
                submitted.run.finish();
            }
        }
    }
}

impl<B: Backend> State<B> {
    fn spec(&self, id: DeviceId) -> Result<DeviceSpec> {
        self.registrations
            .iter()
            .find(|registration| registration.id == id)
            .map(|registration| registration.spec.clone())
            .ok_or(RequestError::UnknownDevice(id))
    }

    fn run(&self, id: RunId) -> Result<&SubmittedRun> {
        self.runs
            .iter()
            .find(|run| run.id == id)
            .ok_or(RequestError::UnknownRun(id))
    }

    fn forget_old_runs(&mut self) {
        let finished = self.runs.iter().filter(|run| run.run.is_finished()).count();
        let mut excess = (finished + 1).saturating_sub(FINISHED_RUNS);
        self.runs.retain(|run| {
            let forget = excess > 0 && run.run.is_finished();
            excess -= usize::from(forget);
            !forget
        });
    }
}

fn reply<T: 'static>(sender: Sender<T>, result: T) -> Reply {
    Box::new(move || {
        // The client may have stopped waiting.
        let _ = sender.send(result);
    })
}

fn receive<T>(result: &Receiver<Result<T, ExecuteError>>) -> Result<T> {
    // The job is dropped without a reply only if its thread has panicked.
    Ok(result.recv().map_err(|_| RequestError::Internal)??)
}

/// The real device behind a connection, which only one run may use at a time.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct DeviceKey(String);

impl DeviceKey {
    fn of(connection: &ConnectionPlan) -> Self {
        Self(match connection {
            ConnectionPlan::Adb { address, .. } => format!("adb-{}", normalize_address(address)),
            ConnectionPlan::Waydroid { .. } => "waydroid".to_owned(),
            ConnectionPlan::PlayCover { address, .. } => {
                format!("playcover-{}", normalize_address(address))
            }
        })
    }

    /// A name that is valid on all file systems and different for each key.
    fn file_name(&self) -> String {
        let mut name = String::new();
        for byte in self.0.bytes() {
            if byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'.') {
                name.push(byte.into());
            } else {
                name.push_str(&format!("%{byte:02X}"));
            }
        }
        name + ".lock"
    }
}

/// ADB reaches an emulator on this machine by name or by port: `emulator-5554` listens on the next
/// port, 5555.
fn normalize_address(address: &str) -> String {
    let port = address
        .strip_prefix("emulator-")
        .and_then(|port| port.parse::<u16>().ok()?.checked_add(1))
        .or_else(|| address.strip_prefix("localhost:")?.parse().ok());
    match port {
        Some(port) => format!("127.0.0.1:{port}"),
        None => address.to_owned(),
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests;
