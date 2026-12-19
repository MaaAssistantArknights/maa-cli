//! The process that owns a worker.

use std::{
    ffi::OsString,
    io::{self, BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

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
    /// Destroying the instance, which waits for running tasks to stop.
    pub shutdown: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            startup: Duration::from_secs(10),
            load: Duration::from_secs(60),
            call: Duration::from_secs(10),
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
    pub fn launch(&self, spec: &CoreSpec) -> Result<Worker> {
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
            } => {}
            Message::Hello { protocol } => {
                return Err(Error::ProtocolMismatch {
                    expected: PROTOCOL_VERSION,
                    found: protocol,
                });
            }
            _ => return Err(Error::UnexpectedMessage),
        }
        worker.call::<()>(&Request::Load(spec.clone()), self.timeouts.load)?;
        Ok(worker)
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

    /// Create the instance, replacing the previous one together with its connection and tasks.
    ///
    /// Fails with [`CallError::Busy`](crate::CallError::Busy) if tasks are running.
    pub fn create_instance(&mut self, options: InstanceOptions) -> Result<()> {
        self.request(Request::CreateInstance(options))
    }

    /// MaaCore validates the parameters here. No connection is needed.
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

    /// Whether the last connection attempt succeeded. MaaCore does not check the device again.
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
            self.kill();
            return Err(Error::UnexpectedMessage);
        };
        serde_json::from_value(reply?).map_err(|_| {
            self.kill();
            Error::UnexpectedMessage
        })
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
    use crate::{CallError, testing};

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
        assert!(matches!(
            launch("newer"),
            Err(Error::ProtocolMismatch { expected, found }) if found == expected + 1
        ));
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
