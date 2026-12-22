//! The process that owns a worker.

use std::{
    ffi::OsString,
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

use base64::prelude::{BASE64_STANDARD, Engine};
use log::{debug, warn};
use maa_types::{
    TaskType,
    primitive::{AsstAsyncCallId, AsstTaskId},
};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{
    Error, Result,
    protocol::{
        Callback, Connection, CoreSpec, InstanceOptions, Message, PROTOCOL_VERSION, Request,
    },
};

/// How long a worker may take to answer before it is killed.
#[derive(Clone, Copy, Debug)]
pub struct Timeouts {
    /// From starting the process to its first message.
    pub startup: Duration,
    /// Loading the library and all resources.
    pub load: Duration,
    pub call: Duration,
    /// Fetching an image, which waits for MaaCore to finish the screenshot it is taking. MaaCore
    /// gives adb 20 seconds for it.
    pub image: Duration,
    /// Destroying the instance, which waits for running tasks to stop.
    pub shutdown: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            startup: Duration::from_secs(10),
            load: Duration::from_secs(60),
            call: Duration::from_secs(10),
            image: Duration::from_secs(30),
            shutdown: Duration::from_secs(10),
        }
    }
}

/// Describes how to start a worker process. The program must call [`serve`](crate::serve).
#[derive(Clone, Debug)]
pub struct Launcher {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub timeouts: Timeouts,
}

impl Launcher {
    pub fn new(program: impl Into<PathBuf>, args: impl IntoIterator<Item = OsString>) -> Self {
        Self {
            program: program.into(),
            args: args.into_iter().collect(),
            timeouts: Timeouts::default(),
        }
    }

    /// Start a worker and load MaaCore in it.
    ///
    /// Fails with [`CallError::UpdateInProgress`](crate::CallError::UpdateInProgress) if an updater
    /// has locked one of [`CoreSpec::locks`].
    pub fn launch(&self, spec: &CoreSpec) -> Result<Worker> {
        let mut worker = self.start()?;
        worker.call::<()>(&Request::Load(spec.clone()), self.timeouts.load)?;
        Ok(worker)
    }

    /// Get the version of a MaaCore library from a process that ends right afterwards.
    ///
    /// Nothing is locked, so the result is only reliable if the library is not being replaced.
    pub fn core_version(&self, library: &Path) -> Result<String> {
        self.start()?
            .call(&Request::Version(library.to_path_buf()), self.timeouts.load)
    }

    fn start(&self) -> Result<Worker> {
        let mut command = Command::new(&self.program);
        command
            .args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        detach_from_terminal(&mut command);

        let mut child = command.spawn().map_err(Error::Spawn)?;
        let stdin = child.stdin.take().expect("stdin is piped");
        let stdout = child.stdout.take().expect("stdout is piped");
        debug!("Started MaaCore worker {}", child.id());

        let (control_sender, control) = mpsc::channel();
        let (callback_sender, callbacks) = mpsc::channel();
        // A separate thread keeps the pipe empty, otherwise the callbacks would block MaaCore.
        thread::spawn(move || read_messages(stdout, &control_sender, &callback_sender));

        let mut worker = Worker {
            child,
            stdin,
            control,
            callbacks,
            timeouts: self.timeouts,
        };
        match worker.receive(self.timeouts.startup)? {
            Message::Hello {
                protocol: PROTOCOL_VERSION,
            } => Ok(worker),
            Message::Hello { protocol } => Err(Error::ProtocolMismatch {
                expected: PROTOCOL_VERSION,
                found: protocol,
            }),
            _ => Err(Error::UnexpectedMessage),
        }
    }
}

/// Keep Ctrl-C in the terminal from killing the worker, so its owner can stop it properly.
fn detach_from_terminal(command: &mut Command) {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(command, CREATE_NO_WINDOW);
    }
}

fn read_messages(stdout: ChildStdout, control: &Sender<Message>, callbacks: &Sender<Callback>) {
    for line in BufReader::new(stdout).split(b'\n') {
        let Ok(line) = line else { return };
        match serde_json::from_slice(&line) {
            // The receivers are gone when the worker is dropped. Keep reading until it exits.
            Ok(Message::Callback(callback)) => drop(callbacks.send(callback)),
            Ok(message) => drop(control.send(message)),
            Err(_) => warn!(
                "Unexpected output of the MaaCore worker: {}",
                String::from_utf8_lossy(&line)
            ),
        }
    }
}

/// A process that has loaded MaaCore and hosts at most one MaaCore instance.
///
/// The methods map to those of [`maa_core::Assistant`]. [`Error::Call`] leaves the worker usable,
/// any other error means that it is gone and must be replaced.
///
/// Dropping a worker kills the process without stopping the running tasks first.
pub struct Worker {
    child: Child,
    stdin: ChildStdin,
    control: Receiver<Message>,
    callbacks: Receiver<Callback>,
    timeouts: Timeouts,
}

impl Worker {
    /// The process ID of the worker.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Lock the device until the worker process ends. Locking the same path again does nothing.
    ///
    /// Fails with [`CallError::DeviceInUse`](crate::CallError::DeviceInUse) if the path is locked
    /// elsewhere, which includes a [`DeviceLock`](crate::DeviceLock) held by this process.
    ///
    /// A worker serves one device only. Another path fails with
    /// [`CallError::OtherDevice`](crate::CallError::OtherDevice) and needs a new worker.
    pub fn lock_device(&mut self, path: impl Into<PathBuf>) -> Result<()> {
        self.request(Request::LockDevice(path.into()))
    }

    /// Create the instance, replacing the previous one together with its connection and tasks.
    ///
    /// Fails with [`CallError::Busy`](crate::CallError::Busy) if tasks are running.
    pub fn create_instance(&mut self, options: InstanceOptions) -> Result<()> {
        self.request(Request::CreateInstance(options))
    }

    /// MaaCore validates the parameters here. No connection is needed.
    ///
    /// Fails with [`CallError::Busy`](crate::CallError::Busy) if previous tasks have not finished,
    /// even if they were asked to stop.
    pub fn append_task(&mut self, task_type: TaskType, params: Value) -> Result<AsstTaskId> {
        self.request(Request::AppendTask { task_type, params })
    }

    /// Start connecting and return without waiting for the result.
    ///
    /// The result is reported by an `AsyncCallInfo` callback with the returned ID. MaaCore cannot
    /// cancel the attempt, and [`stop`](Self::stop) would block until it ends, so drop the worker
    /// to give up.
    pub fn connect(&mut self, connection: Connection) -> Result<AsstAsyncCallId> {
        self.request(Request::Connect(connection))
    }

    /// Whether MaaCore has a connection. MaaCore does not check the device again.
    ///
    /// Use the callback of [`connect`](Self::connect) to find out whether the attempt succeeded:
    /// this is also true if MaaCore rejected the resolution of the device.
    pub fn connected(&mut self) -> Result<bool> {
        self.request(Request::Connected)
    }

    /// Start the appended tasks.
    ///
    /// Fails with [`CallError::Busy`](crate::CallError::Busy) if previous tasks have not finished,
    /// even if they were asked to stop.
    pub fn start(&mut self) -> Result<()> {
        self.request(Request::Start)
    }

    /// Whether any task is running. The last callbacks may arrive shortly after this turns false.
    pub fn running(&mut self) -> Result<bool> {
        self.request(Request::Running)
    }

    /// Ask the running tasks to stop and remove all pending tasks.
    ///
    /// The current task has stopped once [`running`](Self::running) returns false.
    pub fn stop(&mut self) -> Result<()> {
        self.request(Request::Stop)
    }

    /// Take a screenshot and return without waiting for the result.
    ///
    /// The result is reported by an `AsyncCallInfo` callback with the returned ID. If
    /// `details.ret` is true, [`image`](Self::image) returns the new frame. Otherwise, for example
    /// without a connection, it still returns the previous one.
    ///
    /// MaaCore does not try to reconnect here, so this shows whether the device still answers.
    ///
    /// This is also possible while tasks are running and does not affect them, but MaaCore takes
    /// one screenshot at a time, so the result can be late.
    pub fn screencap(&mut self) -> Result<AsstAsyncCallId> {
        self.request(Request::Screencap)
    }

    /// Click and return without waiting for the result. The coordinates refer to the pixels of
    /// [`image`](Self::image).
    ///
    /// The result is reported by an `AsyncCallInfo` callback with the returned ID. Wait for it
    /// before starting tasks, which would run at the same time as the click.
    ///
    /// Only call this after `connect` has reported success. MaaCore crashes if the attempt failed
    /// after the device had been reached, for example because of its resolution.
    ///
    /// Fails with [`CallError::Busy`](crate::CallError::Busy) if tasks are running.
    pub fn click(&mut self, x: i32, y: i32) -> Result<AsstAsyncCallId> {
        self.request(Request::Click { x, y })
    }

    /// The last frame as a PNG, scaled to 1280 × 720 pixels. `None` without a connection.
    ///
    /// The frame comes from [`screencap`](Self::screencap), from running tasks or from connecting,
    /// whichever was last. Do not call this while a connection attempt is pending.
    ///
    /// MaaCore holds the frame back while it is taking a screenshot, and also while it tries to
    /// reconnect, which can take minutes. The worker does not answer anything else meanwhile and is
    /// killed after [`Timeouts::image`]. So do not call this after a `ConnectionInfo` callback has
    /// reported `Reconnecting`, until one reports `Reconnected` or `Disconnect`.
    pub fn image(&mut self) -> Result<Option<Vec<u8>>> {
        let image: Option<String> = self.call(&Request::Image, self.timeouts.image)?;
        image
            .map(|image| BASE64_STANDARD.decode(image))
            .transpose()
            .map_err(|_| self.unexpected_message())
    }

    /// Wait for the next callback. Returns `None` if there is none within the timeout.
    ///
    /// Callbacks received before the worker exited are returned before [`Error::Exited`].
    pub fn next_callback(&mut self, timeout: Duration) -> Result<Option<Callback>> {
        match self.callbacks.recv_timeout(timeout) {
            Ok(callback) => Ok(Some(callback)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(self.exited()),
        }
    }

    /// Destroy the instance and end the process.
    ///
    /// The process is killed if this takes too long, which is reported as [`Error::Timeout`].
    pub fn shutdown(mut self) -> Result<()> {
        let timeout = self.timeouts.shutdown;
        self.call::<()>(&Request::Shutdown, timeout)?;
        if self.wait(timeout).map_err(Error::Io)?.is_none() {
            return Err(Error::Timeout(timeout));
        }
        Ok(())
    }

    fn request<T: DeserializeOwned>(&mut self, request: Request) -> Result<T> {
        self.call(&request, self.timeouts.call)
    }

    fn call<T: DeserializeOwned>(&mut self, request: &Request, timeout: Duration) -> Result<T> {
        let mut line = serde_json::to_vec(request).map_err(|error| Error::Io(error.into()))?;
        line.push(b'\n');
        if self.stdin.write_all(&line).is_err() {
            return Err(self.exited());
        }

        let Message::Reply(reply) = self.receive(timeout)? else {
            return Err(self.unexpected_message());
        };
        serde_json::from_value(reply?).map_err(|_| self.unexpected_message())
    }

    fn unexpected_message(&mut self) -> Error {
        self.kill();
        Error::UnexpectedMessage
    }

    fn receive(&mut self, timeout: Duration) -> Result<Message> {
        match self.control.recv_timeout(timeout) {
            Ok(message) => Ok(message),
            Err(RecvTimeoutError::Timeout) => {
                // A late reply would be taken for the reply to the next request.
                self.kill();
                Err(Error::Timeout(timeout))
            }
            Err(RecvTimeoutError::Disconnected) => Err(self.exited()),
        }
    }

    /// The pipe was closed, so the process has exited or is about to.
    fn exited(&mut self) -> Error {
        const GRACE: Duration = Duration::from_secs(1);
        let status = self.wait(GRACE).and_then(|status| match status {
            Some(status) => Ok(status),
            None => {
                self.kill();
                self.child.wait()
            }
        });
        status.map_or_else(Error::Io, Error::Exited)
    }

    fn wait(&mut self, timeout: Duration) -> io::Result<Option<ExitStatus>> {
        let deadline = Instant::now() + timeout;
        loop {
            let status = self.child.try_wait()?;
            if status.is_some() || Instant::now() >= deadline {
                return Ok(status);
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn kill(&mut self) {
        // Killing only fails if the process is already gone.
        if self.is_alive() && self.child.kill().is_ok() {
            let _ = self.child.wait();
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.kill();
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_types::MessageKind;

    use super::*;
    use crate::{CallError, DeviceLock, testing};

    fn launch(mode: &str) -> Result<Worker> {
        testing::launcher(mode).launch(&testing::spec("missing".as_ref()))
    }

    #[test]
    fn shutdown() {
        let mut worker = launch("ok").unwrap();
        assert!(worker.is_alive());
        worker.start().unwrap();
        worker.shutdown().unwrap();
    }

    #[test]
    fn protocol_mismatch() {
        let error = launch("newer").err().unwrap();
        assert!(matches!(
            error,
            Error::ProtocolMismatch { expected, found } if found == expected + 1
        ));
        assert!(error.to_string().contains("restart `maa serve`"));
    }

    #[test]
    fn core_version() {
        let library = Path::new("libMaaCore");
        let version = testing::launcher("ok").core_version(library).unwrap();
        assert_eq!(version, "libMaaCore");

        assert!(matches!(
            testing::launcher("real").core_version("/missing/libMaaCore".as_ref()),
            Err(Error::Call(CallError::Core(_)))
        ));
    }

    #[test]
    fn files_are_locked_while_worker_lives() {
        let dir = tempfile::tempdir().unwrap();
        let locks = ["core.lock", "resource.lock"].map(|name| dir.path().join(name));
        let spec = CoreSpec {
            locks: locks.to_vec(),
            ..testing::spec(dir.path())
        };
        // An updater takes the same kind of lock.
        let update = || DeviceLock::try_acquire(&locks[1]).unwrap();

        let updating = update().unwrap();
        for mode in ["ok", "real"] {
            assert!(matches!(
                testing::launcher(mode).launch(&spec),
                Err(Error::Call(CallError::UpdateInProgress))
            ));
        }
        drop(updating);

        let first = testing::launcher("ok").launch(&spec).unwrap();
        let second = testing::launcher("ok").launch(&spec).unwrap();
        first.shutdown().unwrap();
        assert!(update().is_none());
        drop(second);
        assert!(update().is_some());
    }

    #[test]
    fn device_is_locked_by_one_worker() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("device.lock");
        let mut first = launch("ok").unwrap();
        let mut second = launch("ok").unwrap();

        first.lock_device(&path).unwrap();
        first.lock_device(&path).unwrap();
        assert!(matches!(
            first.lock_device(dir.path().join("other.lock")),
            Err(Error::Call(CallError::OtherDevice))
        ));
        assert!(matches!(
            second.lock_device(&path),
            Err(Error::Call(CallError::DeviceInUse))
        ));
        assert!(DeviceLock::try_acquire(&path).unwrap().is_none());

        first.shutdown().unwrap();
        second.lock_device(&path).unwrap();
    }

    #[test]
    fn locks_are_not_inherited() {
        let dir = tempfile::tempdir().unwrap();
        let device = dir.path().join("device.lock");
        let file = dir.path().join("core.lock");
        let spec = CoreSpec {
            locks: vec![file.clone()],
            ..testing::spec(dir.path())
        };

        let mut worker = testing::launcher("orphan").launch(&spec).unwrap();
        worker.lock_device(&device).unwrap();
        let start = Instant::now();
        worker.start().unwrap();
        drop(worker);

        assert!(DeviceLock::try_acquire(&device).unwrap().is_some());
        assert!(DeviceLock::try_acquire(&file).unwrap().is_some());
        assert!(start.elapsed() < testing::ORPHAN_LIFETIME);
    }

    #[test]
    fn image() {
        assert_eq!(launch("ok").unwrap().image().unwrap(), None);
        let image = launch("busy").unwrap().image().unwrap();
        assert_eq!(image.as_deref(), Some(testing::IMAGE));

        let mut worker = launch("garbled").unwrap();
        assert!(matches!(worker.image(), Err(Error::UnexpectedMessage)));
        assert!(!worker.is_alive());
    }

    #[test]
    fn timeout_kills_worker() {
        let mut worker = launch("hang").unwrap();
        assert!(matches!(worker.start(), Err(Error::Timeout(_))));
        assert!(!worker.is_alive());
        assert!(matches!(worker.running(), Err(Error::Exited(_))));
    }

    #[test]
    fn crash_is_reported_after_callbacks() {
        let mut worker = launch("crash").unwrap();
        assert!(matches!(
            worker.start(),
            Err(Error::Exited(status)) if status.code() == Some(3)
        ));

        let timeout = Duration::from_secs(1);
        let callback = worker.next_callback(timeout).unwrap().unwrap();
        assert_eq!(callback.kind, MessageKind::TaskChainStart);
        assert!(matches!(
            worker.next_callback(timeout),
            Err(Error::Exited(_))
        ));
    }

    #[test]
    fn no_callback() {
        let mut worker = launch("ok").unwrap();
        assert_eq!(worker.next_callback(Duration::ZERO).unwrap(), None);
    }

    #[test]
    fn missing_program() {
        let launcher = Launcher::new("/missing/maa", []);
        assert!(matches!(
            launcher.launch(&testing::spec("missing".as_ref())),
            Err(Error::Spawn(_))
        ));
    }

    #[test]
    fn load_failure_is_reported() {
        assert!(matches!(
            launch("real"),
            Err(Error::Call(CallError::Core(_)))
        ));
    }

    #[test]
    fn worker_exits_with_its_owner() {
        let launcher = testing::launcher("real");
        let mut child = Command::new(launcher.program)
            .args(launcher.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        drop(child.stdin.take());
        assert!(child.wait().unwrap().success());
    }
}
