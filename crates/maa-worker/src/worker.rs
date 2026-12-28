//! The side of the process that owns a worker.

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
    pin::pin,
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use log::debug;
use serde::Serialize;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::{mpsc, oneshot, watch},
    time::timeout,
};

use crate::{
    Connection, CoreSpec, Error, Event, Frame, Lost, Rejected, ReportRequest, Result, Task,
    protocol::{
        self, Greeting, HEADER_LEN, Launch, PROTOCOL_VERSION, Request, Response, Value,
        decode_header,
    },
};

/// The time limits of a worker, which is killed when it exceeds one of them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Timeouts {
    /// The time from the start of the process to its first message.
    pub startup: Duration,
    /// The additional time to load the library and all resources.
    pub load: Duration,
    /// The time to connect or to click.
    ///
    /// While connecting, MaaCore gives adb commands up to a minute. If adb fails during a click,
    /// MaaCore reconnects up to five times, which takes about a minute. If adb hangs every time,
    /// that takes much longer than this limit.
    pub connect: Duration,
    /// The time for any other operation. MaaCore gives adb 20 seconds to take a screenshot or to
    /// exit.
    pub call: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            startup: Duration::from_secs(10),
            load: Duration::from_secs(60),
            connect: Duration::from_secs(150),
            call: Duration::from_secs(30),
        }
    }
}

/// A launcher for worker processes.
#[derive(Clone, Debug)]
pub struct Launcher {
    program: PathBuf,
    args: Vec<OsString>,
    /// Whether the process first prints the output of the test harness.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) in_test_harness: bool,
}

impl Launcher {
    /// Creates a launcher that runs `program` with `args`.
    ///
    /// When started this way, the program must call [`serve`](crate::serve()).
    pub fn new(
        program: impl Into<PathBuf>,
        args: impl IntoIterator<Item = impl Into<OsString>>,
    ) -> Self {
        Self {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
            #[cfg(any(test, feature = "testing"))]
            in_test_harness: false,
        }
    }

    /// Returns the program used to start workers, without resolving symbolic links.
    pub fn program(&self) -> &Path {
        &self.program
    }

    /// Starts a worker process and loads MaaCore in it.
    ///
    /// This does not access the device. MaaCore writes its logs and caches to `user_dir`, which no
    /// other process may use at the same time.
    ///
    /// The nonblocking `report` handler receives private requests separately from [`Events`],
    /// including during setup. Use [`drop`] to discard them.
    ///
    /// This must be called within a Tokio runtime with I/O and time enabled, like all other
    /// methods.
    ///
    /// # Errors
    ///
    /// The process has already ended when this returns an error, so there is no worker to continue
    /// with, not even after [`Error::Rejected`].
    ///
    /// [`Rejected::VersionRemoved`] means that one of the [`CoreSpec::locks`] is missing or locked
    /// exclusively, which only happens while an old version is being deleted. If a lock fails for
    /// another reason, this returns [`Rejected::Lock`].
    ///
    /// # Cancel safety
    ///
    /// The process is killed if the future is dropped.
    pub async fn launch(
        &self,
        core: &CoreSpec,
        user_dir: &Path,
        report: impl Fn(ReportRequest) + Send + 'static,
    ) -> Result<(Worker, Events)> {
        let launch = Launch::Worker {
            core: core.clone(),
            user_dir: user_dir.to_owned(),
        };
        self.start(&launch, Timeouts::default(), report).await
    }

    /// Returns the version of a MaaCore library, for example `v6.0.0`.
    ///
    /// The library is loaded in a temporary process, which has ended when this returns. This needs
    /// neither resources nor a user directory. The caller should hold a shared lock on the library
    /// in the meantime, as described for [`CoreSpec::locks`].
    pub async fn core_version(&self, library: &Path) -> Result<String> {
        let launch = Launch::Version {
            library: library.to_owned(),
        };
        let (mut worker, _events) = self.start(&launch, Timeouts::default(), drop).await?;
        let version = std::mem::take(&mut worker.version);
        // The answer is right, no matter how the process ends.
        let _ = worker.shutdown().await;
        Ok(version)
    }

    pub(crate) async fn start(
        &self,
        launch: &Launch,
        timeouts: Timeouts,
        report: impl Fn(ReportRequest) + Send + 'static,
    ) -> Result<(Worker, Events)> {
        let process = self.spawn().map_err(|error| Lost::Spawn(Arc::new(error)))?;
        #[cfg(any(test, feature = "testing"))]
        let process = if self.in_test_harness {
            crate::fake::skip_test_harness(process).await
        } else {
            process
        };
        Worker::load(process, launch, timeouts, report).await
    }

    fn spawn(&self) -> io::Result<Process> {
        let mut command = Command::new(&self.program);
        command
            .args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true);
        // Keep Ctrl-C in the terminal from reaching the worker, so its owner can stop it properly.
        #[cfg(unix)]
        command.process_group(0);
        #[cfg(windows)]
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);

        let mut child = command.spawn()?;
        debug!("Started MaaCore process {:?}", child.id());
        let stdin = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let stdout = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        Ok(Process {
            child,
            stdin,
            stdout: BufReader::new(stdout),
        })
    }
}

/// A worker process that has just been started.
pub(crate) struct Process {
    child: Child,
    stdin: ChildStdin,
    pub stdout: BufReader<ChildStdout>,
}

type Reply = Result<(Value, Vec<u8>), Rejected>;

/// A handle to a process that has loaded MaaCore.
///
/// While a task is running, all operations except [`version`](Self::version),
/// [`is_lost`](Self::is_lost), [`stop`](Self::stop), [`shutdown`](Self::shutdown) and
/// [`kill`](Self::kill) return [`Rejected::Busy`]. Without a connection, [`start`](Self::start),
/// [`screenshot`](Self::screenshot) and [`click`](Self::click) return [`Rejected::NotConnected`].
///
/// Dropping the `Worker` kills the process, but does not wait until it has ended, unlike
/// [`shutdown`](Self::shutdown) and [`kill`](Self::kill).
///
/// # Cancel safety
///
/// The operations are not cancel safe. If the future of an operation is dropped before it
/// completes, the process is killed, because it is unknown how far MaaCore got. To cancel a running
/// task, use [`stop`](Self::stop) instead.
#[derive(Debug)]
pub struct Worker {
    /// The version of MaaCore.
    version: String,
    stdin: ChildStdin,
    replies: mpsc::Receiver<Reply>,
    /// The connection to the supervisor, which kills the process when this is dropped.
    alive: Option<oneshot::Sender<()>>,
    /// The reason why the process has ended, set by the supervisor.
    ended: watch::Receiver<Option<Lost>>,
    /// The reason why this side has given up the worker.
    given_up: Option<Lost>,
    timeouts: Timeouts,
}

/// The events of a worker in the order in which they occurred.
///
/// They are buffered without a limit, so that a slow reader never blocks MaaCore. Unread events
/// occupy memory, so keep receiving them.
#[derive(Debug)]
pub struct Events(mpsc::UnboundedReceiver<Event>);

impl Events {
    /// Receives the next event.
    ///
    /// Returns `None` once the process has ended and all events have been received.
    ///
    /// # Cancel safety
    ///
    /// This method is cancel safe. No event is lost if the future is dropped.
    pub async fn recv(&mut self) -> Option<Event> {
        self.0.recv().await
    }
}

impl Worker {
    /// Creates a worker from a new process and waits until it has loaded MaaCore.
    async fn load(
        process: Process,
        launch: &Launch,
        timeouts: Timeouts,
        report: impl Fn(ReportRequest) + Send + 'static,
    ) -> Result<(Self, Events)> {
        let Process {
            child,
            stdin,
            stdout,
        } = process;
        // There is never more than one reply.
        let (reply_sender, replies) = mpsc::channel(1);
        let (event_sender, events) = mpsc::unbounded_channel();
        let (alive, given_up) = oneshot::channel();
        let (ended_sender, ended) = watch::channel(None);
        tokio::spawn(async move {
            let read = read_responses(
                stdout,
                timeouts.startup,
                reply_sender,
                &event_sender,
                report,
            );
            let lost = supervise(child, read, given_up).await;
            debug!("The MaaCore process is gone: {lost}");
            ended_sender.send_replace(Some(lost));
        });

        let mut worker = Self {
            version: String::new(),
            stdin,
            replies,
            alive: Some(alive),
            ended,
            given_up: None,
            timeouts,
        };
        match worker.call(launch, timeouts.startup + timeouts.load).await {
            Ok((Value::Version(version), _)) => {
                worker.version = version;
                Ok((worker, Events(events)))
            }
            Ok((value, _)) => Err(worker.unexpected(&value).await),
            Err(error) => {
                // After a rejection the process ends by itself. Killing it would interrupt that.
                let _ = worker.shutdown().await;
                Err(error)
            }
        }
    }

    /// Returns the version of MaaCore, for example `v6.0.0`.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Connects to the device.
    ///
    /// An existing connection is closed first, even if the new attempt fails. It is never reused,
    /// because a device that still delivers screenshots may have lost the touch input. To check an
    /// existing connection, take a [`screenshot`](Self::screenshot) instead.
    ///
    /// MaaCore cannot cancel the attempt. To give up, drop the future and [`kill`](Self::kill) the
    /// worker.
    ///
    /// # Errors
    ///
    /// Returns [`Rejected::ConnectFailed`] with the reported problem, for example
    /// `UnsupportedResolution: Not 16:9 (1920 × 1200)`, or `unknown` if none was reported.
    pub async fn connect(&mut self, connection: &Connection) -> Result<()> {
        let request = Request::Connect(connection.clone());
        self.call(&request, self.timeouts.connect).await?;
        Ok(())
    }

    /// Checks the parameters of tasks without running them.
    ///
    /// This does not need a connection. MaaCore creates the tasks and discards them again. A few of
    /// them, for example `SingleStep`, change its global state in the process.
    ///
    /// # Errors
    ///
    /// Returns [`Rejected::InvalidTask`] with the index of the first task that MaaCore does not
    /// accept. MaaCore does not return the reason, but may explain it in a message, which can
    /// arrive a little later.
    pub async fn check(&mut self, tasks: &[Task]) -> Result<()> {
        self.request(Request::Check(tasks.to_vec())).await?;
        Ok(())
    }

    /// Starts a task.
    ///
    /// Its end is reported by an [`Event::Finished`]. Receive that event before starting another
    /// task, because it does not tell which task has ended. The task is stopped if the connection
    /// is lost.
    ///
    /// # Errors
    ///
    /// Returns [`Rejected::InvalidTask`] with index 0 if MaaCore does not accept the task.
    pub async fn start(&mut self, task: &Task) -> Result<()> {
        self.request(Request::Start(task.clone())).await?;
        Ok(())
    }

    /// Requests the running task to stop. Does nothing if there is none.
    ///
    /// The task has stopped once [`Event::Finished`] arrives. If that takes too long,
    /// [`kill`](Self::kill) the worker.
    pub async fn stop(&mut self) -> Result<()> {
        self.request(Request::Stop).await?;
        Ok(())
    }

    /// Sets whether to pause the battle while deploying operators.
    ///
    /// This has no effect with the touch modes `adb` and `MacPlayTools`.
    pub async fn set_deployment_with_pause(&mut self, enabled: bool) -> Result<()> {
        self.request(Request::SetDeploymentWithPause(enabled))
            .await?;
        Ok(())
    }

    /// Takes a new screenshot.
    ///
    /// # Errors
    ///
    /// Returns [`Rejected::ScreenshotFailed`] if MaaCore could not take one.
    pub async fn screenshot(&mut self) -> Result<Frame> {
        match self.request(Request::Screenshot).await? {
            (Value::Frame, png) => Ok(Frame(png)),
            (value, _) => Err(self.unexpected(&value).await),
        }
    }

    /// Clicks the pixel at this position of a [`Frame`].
    ///
    /// If adb fails, MaaCore first tries to reconnect, which takes about a minute. If adb hangs,
    /// this can time out, and the worker is lost.
    ///
    /// # Errors
    ///
    /// Returns [`Rejected::OutsideFrame`] if the position is not part of the frame, and
    /// [`Rejected::ClickFailed`] if MaaCore could not click.
    pub async fn click(&mut self, x: i32, y: i32) -> Result<()> {
        self.call(&Request::Click { x, y }, self.timeouts.connect)
            .await?;
        Ok(())
    }

    /// Returns whether the worker is lost, for example because MaaCore has crashed in the meantime.
    ///
    /// Every operation returns [`Error::Lost`] then.
    pub fn is_lost(&self) -> bool {
        self.alive.is_none() || self.ended.borrow().is_some()
    }

    /// Shuts MaaCore down and waits until the process has ended. A running task is aborted.
    ///
    /// # Errors
    ///
    /// Returns an error if the process crashed, or had to be killed because it took too long. It
    /// has ended in these cases as well.
    ///
    /// # Cancel safety
    ///
    /// The process is killed if the future is dropped. Call this again to wait until it has ended.
    pub async fn shutdown(&mut self) -> Result<(), Lost> {
        if let Some(alive) = self.alive.take() {
            let request = protocol::encode(&Request::Shutdown, &[])?;
            let limit = self.timeouts.call;
            let ended = timeout(limit, async {
                // If this fails, the process is already gone.
                let _ = self.stdin.write_all(&request).await;
                let _ = self.ended.wait_for(Option::is_some).await;
            });
            if ended.await.is_err() {
                self.given_up = Some(Lost::Timeout(limit));
            }
            drop(alive);
        }
        match self.lost().await {
            Lost::Exited(status) if status.success() => Ok(()),
            lost => Err(lost),
        }
    }

    /// Kills the process and waits until it has ended.
    ///
    /// Returns why the worker was lost if that happened before.
    ///
    /// An adb command that MaaCore has already started, for example a click, may still be carried
    /// out.
    pub async fn kill(mut self) -> Lost {
        self.lost().await
    }

    async fn request(&mut self, request: Request) -> Result<(Value, Vec<u8>)> {
        self.call(&request, self.timeouts.call).await
    }

    /// Sends a request and waits for the reply.
    async fn call(
        &mut self,
        message: &impl Serialize,
        limit: Duration,
    ) -> Result<(Value, Vec<u8>)> {
        // Dropping it together with this future kills the process.
        let Some(alive) = self.alive.take() else {
            return Err(self.lost().await.into());
        };
        let message = match protocol::encode(message, &[]) {
            Ok(message) => message,
            Err(error) => {
                drop(alive);
                self.given_up = Some(error.into());
                return Err(self.lost().await.into());
            }
        };
        self.given_up = Some(Lost::Abandoned);

        let reply = timeout(limit, async {
            self.stdin.write_all(&message).await?;
            io::Result::Ok(self.replies.recv().await)
        })
        .await;
        self.given_up = match reply {
            Ok(Ok(Some(reply))) => {
                self.alive = Some(alive);
                self.given_up = None;
                return Ok(reply?);
            }
            // The process is gone, and the supervisor knows why.
            Ok(Ok(None) | Err(_)) => None,
            Err(_) => Some(Lost::Timeout(limit)),
        };
        drop(alive);
        Err(self.lost().await.into())
    }

    async fn unexpected(&mut self, value: &Value) -> Error {
        self.given_up = Some(invalid_data(format!("unexpected reply: {value:?}")).into());
        self.lost().await.into()
    }

    /// Kills the process unless it has already ended, waits for its end and returns the reason.
    async fn lost(&mut self) -> Lost {
        self.alive = None;
        let ended = match self.ended.wait_for(Option::is_some).await {
            Ok(ended) => ended.clone(),
            // The runtime is shutting down.
            Err(_) => None,
        };
        self.given_up.clone().or(ended).unwrap_or(Lost::Abandoned)
    }
}

/// Supervises the process until it has ended, and returns the reason.
///
/// The process can be killed at any time until then, even if it has closed its standard output or
/// stopped in the middle of a message. `read` is never restarted, so that no part of a message gets
/// lost, and everything that was written before the process ended is still read.
async fn supervise(
    mut child: Child,
    read: impl Future<Output = Result<(), Lost>>,
    mut given_up: oneshot::Receiver<()>,
) -> Lost {
    let mut read = pin!(read);
    let mut result = None;
    let mut killed = false;
    loop {
        tokio::select! {
            read_result = &mut read, if result.is_none() => {
                if read_result.is_err() {
                    let _ = child.start_kill();
                    killed = true;
                }
                result = Some(read_result);
            }
            _ = &mut given_up, if !killed => {
                // This only fails if the process has already ended.
                let _ = child.start_kill();
                killed = true;
            }
            status = child.wait(), if result.is_some() => {
                return match (result, status) {
                    (Some(Err(lost)), _) => lost,
                    (_, Ok(status)) => Lost::Exited(status),
                    (_, Err(error)) => error.into(),
                };
            }
        }
    }
}

/// Forwards everything that the process writes until it closes its standard output.
async fn read_responses(
    mut stdout: BufReader<ChildStdout>,
    startup: Duration,
    replies: mpsc::Sender<Reply>,
    events: &mpsc::UnboundedSender<Event>,
    report: impl Fn(ReportRequest),
) -> Result<(), Lost> {
    let greeting = timeout(startup, read_greeting(&mut stdout))
        .await
        .map_err(|_| Lost::Timeout(startup))??;
    match greeting {
        Some(Greeting::Hello {
            protocol: PROTOCOL_VERSION,
        }) => {}
        Some(Greeting::Hello { protocol }) => {
            return Err(Lost::ProtocolMismatch {
                expected: PROTOCOL_VERSION,
                found: protocol,
            });
        }
        None => return Ok(()),
    }

    loop {
        let (response, data) = match read_response(&mut stdout).await {
            Ok(response) => response,
            // The process has ended, maybe in the middle of a message. Its exit status tells why.
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        // The receivers may already be gone. Keep reading until the process has ended.
        match response {
            Response::Reply(reply) => {
                let reply = reply.map(|value| (value, data));
                if let Err(mpsc::error::TrySendError::Full(_)) = replies.try_send(reply) {
                    return Err(invalid_data("unexpected reply").into());
                }
            }
            Response::Event(event) => drop(events.send(event)),
            Response::Report(request) => report(request),
        }
    }
}

/// Reads the first line that the process writes. Returns `None` at the end of the output.
async fn read_greeting(stdout: &mut BufReader<ChildStdout>) -> io::Result<Option<Greeting>> {
    const MAX_LEN: u64 = 256;
    let mut line = Vec::new();
    stdout.take(MAX_LEN).read_until(b'\n', &mut line).await?;
    if line.is_empty() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_slice(&line)?))
}

/// Reads one message.
///
/// # Errors
///
/// Returns an error of the kind [`io::ErrorKind::UnexpectedEof`] at the end of the output.
async fn read_response(stdout: &mut BufReader<ChildStdout>) -> io::Result<(Response, Vec<u8>)> {
    let mut header = [0; HEADER_LEN];
    stdout.read_exact(&mut header).await?;
    let (json, data) = decode_header(header)?;
    let mut json = vec![0; json];
    stdout.read_exact(&mut json).await?;
    let mut data = vec![0; data];
    stdout.read_exact(&mut data).await?;
    let response =
        serde_json::from_slice(&json).map_err(|error| invalid_data(error.to_string()))?;
    Ok((response, data))
}

fn invalid_data(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{fs::File, path::Path, process::ExitStatus, time::Instant};

    use maa_callback::{
        ConnectionInfo,
        EventKind::{self, TaskChainCompleted, TaskChainStart, TaskChainStopped},
        Failure, SubTaskError,
    };
    use maa_run_types::{ClientType, Controller};
    use maa_types::primitive::AsstTaskId;
    use tokio::{task::JoinSet, time::sleep};

    use super::*;
    use crate::testing::{self, connection, task, tasks};

    const SHORT: Duration = Duration::from_millis(300);

    async fn launch(mode: &str) -> Result<(Worker, Events)> {
        testing::launch_with(mode, "missing".as_ref(), &[], Timeouts::default()).await
    }

    async fn connected() -> (Worker, Events) {
        let (mut worker, events) = launch("fake").await.unwrap();
        worker.connect(&connection("good")).await.unwrap();
        (worker, events)
    }

    /// Receive the messages of a task, and whether it has finished or the worker is gone.
    async fn until_finished(
        events: &mut Events,
    ) -> (Vec<(EventKind, Option<AsstTaskId>)>, Option<bool>) {
        let mut messages = Vec::new();
        loop {
            let event = timeout(Duration::from_secs(10), events.recv()).await;
            match event.expect("the task must end") {
                Some(Event::Message(event)) => {
                    messages.push((event.kind, event.task_id));
                }
                Some(Event::Finished { connected }) => return (messages, Some(connected)),
                None => return (messages, None),
            }
        }
    }

    async fn messages(events: &mut Events) -> Vec<EventKind> {
        let (messages, finished) = until_finished(events).await;
        assert_eq!(finished, Some(true));
        messages.into_iter().map(|(message, _)| message).collect()
    }

    /// Receive events until MaaCore has sent this message `count` times.
    async fn wait_for(events: &mut Events, expected: EventKind, count: usize) {
        for _ in 0..count {
            loop {
                let event = timeout(Duration::from_secs(10), events.recv()).await;
                match event.expect("the message must arrive") {
                    Some(Event::Message(event)) if event.kind == expected => break,
                    Some(Event::Message(_)) => {}
                    event => panic!("{event:?}"),
                }
            }
        }
    }

    #[track_caller]
    fn assert_rejected<T: std::fmt::Debug>(result: Result<T>, expected: &Rejected) {
        match result {
            Err(Error::Rejected(rejected)) => assert_eq!(rejected, *expected),
            result => panic!("expected {expected:?}, got {result:?}"),
        }
    }

    #[tokio::test]
    async fn connect() {
        let (mut worker, _events) = launch("fake").await.unwrap();
        assert_rejected(worker.start(&task("a")).await, &Rejected::NotConnected);
        assert_rejected(worker.screenshot().await, &Rejected::NotConnected);
        assert_rejected(worker.click(1, 1).await, &Rejected::NotConnected);

        let failed = Rejected::ConnectFailed("ConnectFailed: ConfigNotFound".to_owned());
        assert_rejected(worker.connect(&connection("bad")).await, &failed);
        // MaaCore reports the same problem here, but then succeeds with another configuration.
        worker.connect(&connection("fallback")).await.unwrap();
        worker.screenshot().await.unwrap();
        // A failure loses the previous connection.
        assert_rejected(worker.connect(&connection("bad")).await, &failed);
        assert_rejected(worker.screenshot().await, &Rejected::NotConnected);
    }

    #[tokio::test]
    async fn connection_extras() {
        let dir = tempfile::tempdir().unwrap();
        let launched = testing::launch_with("fake", dir.path(), &[], Timeouts::default()).await;
        let (mut worker, _events) = launched.unwrap();
        let device = Connection {
            client_type: ClientType::Official,
            controller: Controller::ModAvd {
                adb: testing::adb("emulator-5554"),
                root: "dir".to_owned(),
            },
        };
        worker.connect(&device).await.unwrap();
        let calls = std::fs::read_to_string(dir.path().join("calls")).unwrap();
        let expected = r#"extras ModAVD {"root":"dir"}"#;
        assert_eq!(calls, format!("load\n{expected}\nconnect emulator-5554\n"));
    }

    #[tokio::test]
    async fn lost_connection() {
        let (mut worker, mut events) = connected().await;
        worker.connect(&connection("drop")).await.unwrap();
        wait_for(
            &mut events,
            EventKind::ConnectionInfo(ConnectionInfo::Disconnect),
            1,
        )
        .await;
        assert_rejected(worker.start(&task("a")).await, &Rejected::NotConnected);

        worker.connect(&connection("good")).await.unwrap();
        worker.start(&task("disconnect")).await.unwrap();
        let (messages, finished) = until_finished(&mut events).await;
        let kinds: Vec<_> = messages.into_iter().map(|(message, _)| message).collect();
        assert_eq!(kinds, [
            TaskChainStart,
            EventKind::ConnectionInfo(ConnectionInfo::Disconnect),
            TaskChainStopped
        ]);
        assert_eq!(finished, Some(false));
    }

    #[tokio::test]
    async fn screenshot_and_click() {
        let (mut worker, mut events) = connected().await;
        let frame = worker.screenshot().await.unwrap();
        assert_eq!(frame.png(), crate::fake::IMAGE);
        worker.click(640, 360).await.unwrap();
        assert_rejected(worker.click(0, 0).await, &Rejected::ClickFailed);
        for (x, y) in [(1280, 0), (0, 720), (-1, 0), (0, -1)] {
            assert_rejected(worker.click(x, y).await, &Rejected::OutsideFrame);
        }

        for address in ["blind", "resized"] {
            worker.connect(&connection(address)).await.unwrap();
            assert_rejected(worker.screenshot().await, &Rejected::ScreenshotFailed);
        }
        wait_for(
            &mut events,
            EventKind::ConnectionInfo(ConnectionInfo::ResolutionChanged(None)),
            1,
        )
        .await;
        assert_rejected(worker.screenshot().await, &Rejected::NotConnected);
    }

    #[tokio::test]
    async fn busy() {
        let (mut worker, mut events) = connected().await;
        worker.start(&task("long")).await.unwrap();
        assert_rejected(worker.connect(&connection("good")).await, &Rejected::Busy);
        assert_rejected(worker.check(&[]).await, &Rejected::Busy);
        assert_rejected(worker.start(&task("a")).await, &Rejected::Busy);
        assert_rejected(worker.screenshot().await, &Rejected::Busy);
        assert_rejected(worker.click(640, 360).await, &Rejected::Busy);
        assert_rejected(
            worker.set_deployment_with_pause(true).await,
            &Rejected::Busy,
        );
        worker.stop().await.unwrap();
        messages(&mut events).await;
        worker.set_deployment_with_pause(true).await.unwrap();
    }

    #[tokio::test]
    async fn complete_tasks() {
        let (mut worker, mut events) = connected().await;
        for name in ["a", "b"] {
            worker.start(&task(name)).await.unwrap();
            let expected = [
                TaskChainStart,
                TaskChainCompleted,
                EventKind::AllTasksCompleted {
                    finished_tasks: vec![],
                },
            ];
            assert_eq!(messages(&mut events).await, expected);
        }
        worker.shutdown().await.unwrap();
        assert!(events.recv().await.is_none());
    }

    #[tokio::test]
    async fn stop() {
        let (mut worker, mut events) = connected().await;
        worker.stop().await.unwrap();

        worker.start(&task("long")).await.unwrap();
        wait_for(&mut events, TaskChainStart, 1).await;
        worker.stop().await.unwrap();
        assert_eq!(messages(&mut events).await, [TaskChainStopped]);
        // Without a final message, and with one that is too late.
        for name in ["late", "straggler"] {
            worker.start(&task(name)).await.unwrap();
            worker.stop().await.unwrap();
            assert_eq!(messages(&mut events).await, [], "{name}");
        }
        // Until the last message of the straggler must have arrived.
        let event = timeout(Duration::from_secs(1), events.recv()).await;
        assert!(event.is_err(), "{event:?}");
    }

    #[tokio::test]
    async fn requests_do_not_delay_the_end() {
        let (mut worker, mut events) = connected().await;
        worker.start(&task("late")).await.unwrap();
        let requests = async {
            loop {
                worker.stop().await.unwrap();
                sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::select! {
            () = requests => {}
            kinds = messages(&mut events) => assert!(kinds.is_empty()),
        }
    }

    #[tokio::test]
    async fn stop_at_any_time_finishes_once() {
        let mut workers = JoinSet::new();
        for offset in 0..8 {
            workers.spawn(async move {
                let (mut worker, mut events) = connected().await;
                for i in 0..6 {
                    worker.start(&task("a")).await.unwrap();
                    sleep(Duration::from_millis(4 * i + offset)).await;
                    worker.stop().await.unwrap();

                    let (messages, finished) = until_finished(&mut events).await;
                    assert_eq!(finished, Some(true));
                    for (_, task_id) in messages {
                        // The fake counts from one.
                        assert_eq!(task_id, Some(AsstTaskId::try_from(i + 1).unwrap()));
                    }
                }
                worker.shutdown().await.unwrap();
                assert!(events.recv().await.is_none());
            });
        }
        while let Some(result) = workers.join_next().await {
            result.unwrap();
        }
    }

    #[tokio::test]
    async fn invalid_task() {
        let (mut worker, mut events) = connected().await;
        worker.check(&tasks(&["a", "b"])).await.unwrap();
        let result = worker.check(&tasks(&["a", "invalid"])).await;
        assert_rejected(result, &Rejected::InvalidTask { index: 1 });
        let result = worker.start(&task("invalid")).await;
        assert_rejected(result, &Rejected::InvalidTask { index: 0 });

        // The explanations of MaaCore arrive later. Nothing of the rejected tasks is left.
        wait_for(
            &mut events,
            EventKind::SubTaskError(SubTaskError {
                what: Some(Failure::CopilotFileReadError),
                subtask: None,
                details: None,
            }),
            2,
        )
        .await;
        worker.start(&task("a")).await.unwrap();
        assert_eq!(messages(&mut events).await.len(), 3);
    }

    #[tokio::test]
    async fn shutdown() {
        let (mut worker, mut events) = launch("fake").await.unwrap();
        worker.connect(&connection("good")).await.unwrap();
        worker.start(&task("long")).await.unwrap();
        worker.shutdown().await.unwrap();
        assert_eq!(until_finished(&mut events).await.1, None);
    }

    #[tokio::test]
    async fn failed_shutdown() {
        let timeouts = Timeouts {
            call: SHORT,
            ..Timeouts::default()
        };
        let (mut worker, _events) =
            testing::launch_with("stuck", "missing".as_ref(), &[], timeouts)
                .await
                .unwrap();
        let result = worker.shutdown().await;
        assert!(matches!(result, Err(Lost::Timeout(SHORT))), "{result:?}");

        let (mut worker, _events) = launch("crash").await.unwrap();
        let result = worker.shutdown().await;
        assert!(matches!(result, Err(Lost::Exited(_))), "{result:?}");
    }

    #[tokio::test]
    async fn crash_loses_no_message() {
        let mut workers = JoinSet::new();
        for _ in 0..8 {
            workers.spawn(async {
                let (mut worker, mut events) = launch("crash").await.unwrap();
                let (messages, finished) = until_finished(&mut events).await;
                assert_eq!((messages.len(), finished), (testing::CRASH_MESSAGES, None));
                timeout(Duration::from_secs(10), async {
                    while !worker.is_lost() {
                        sleep(Duration::from_millis(1)).await;
                    }
                })
                .await
                .unwrap();

                let result = worker.stop().await;
                assert!(matches!(result, Err(Error::Lost(Lost::Exited(_)))));
                let lost = worker.kill().await;
                assert!(matches!(lost, Lost::Exited(status) if !status.success()));
            });
        }
        while let Some(result) = workers.join_next().await {
            result.unwrap();
        }
    }

    #[tokio::test]
    async fn timeout_kills_the_process() {
        let timeouts = Timeouts {
            connect: SHORT,
            ..Timeouts::default()
        };
        let (mut worker, mut events) =
            testing::launch_with("fake", "missing".as_ref(), &[], timeouts)
                .await
                .unwrap();
        for _ in 0..2 {
            let result = worker.connect(&connection("hang")).await;
            assert!(matches!(result, Err(Error::Lost(Lost::Timeout(SHORT)))));
        }
        assert!(events.recv().await.is_none());
        assert!(matches!(worker.kill().await, Lost::Timeout(SHORT)));
    }

    #[tokio::test]
    async fn abandoned_operation_kills_the_process() {
        let (mut worker, mut events) = launch("fake").await.unwrap();
        let connection = connection("hang");
        assert!(timeout(SHORT, worker.connect(&connection)).await.is_err());
        assert!(worker.is_lost());
        // Nobody has to ask for it.
        assert!(events.recv().await.is_none());
        assert!(matches!(
            worker.stop().await,
            Err(Error::Lost(Lost::Abandoned))
        ));
        assert!(matches!(worker.kill().await, Lost::Abandoned));
    }

    #[tokio::test]
    async fn dropped_worker_kills_the_process() {
        let (worker, mut events) = launch("fake").await.unwrap();
        drop(worker);
        assert!(events.recv().await.is_none());
    }

    fn exited(lost: &Lost, is_expected: impl Fn(&ExitStatus) -> bool) -> bool {
        matches!(lost, Lost::Exited(status) if is_expected(status))
    }

    #[tokio::test]
    async fn broken_worker() {
        let error = |mode| async move {
            match launch(mode).await {
                Err(Error::Lost(lost)) => lost,
                result => panic!("{mode}: {result:?}"),
            }
        };
        assert!(matches!(
            error("newer").await,
            Lost::ProtocolMismatch { expected, found } if found == expected + 1
        ));
        assert!(matches!(error("garbled").await, Lost::Io(_)));
        assert!(exited(&error("exit").await, ExitStatus::success));

        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;

            let path = std::ffi::OsStr::from_bytes(b"\xff");
            let result =
                testing::launch_with("fake", path.as_ref(), &[], Timeouts::default()).await;
            assert!(matches!(result, Err(Error::Lost(Lost::Io(_)))));
        }

        // The first one answers the launch, unless the others arrive before that.
        let lost = match launch("many_replies").await {
            Ok((worker, mut events)) => {
                assert!(events.recv().await.is_none());
                worker.kill().await
            }
            Err(Error::Lost(lost)) => lost,
            Err(error) => panic!("{error:?}"),
        };
        assert!(matches!(lost, Lost::Io(_)), "{lost:?}");
    }

    #[tokio::test]
    async fn stuck_worker_can_be_killed() {
        let timeouts = Timeouts {
            startup: SHORT,
            load: SHORT,
            ..Timeouts::default()
        };
        // Before the greeting, and in the middle of a message.
        for mode in ["silent", "half"] {
            let error = testing::launch_with(mode, "missing".as_ref(), &[], timeouts)
                .await
                .err();
            assert!(
                matches!(error, Some(Error::Lost(Lost::Timeout(_)))),
                "{mode}: {error:?}"
            );
        }
    }

    /// Kill a process that has closed its standard output but does not end.
    #[cfg(unix)]
    #[tokio::test]
    async fn closed_output() {
        let mut child = Command::new("/bin/sh")
            .args(["-c", "exec 1>&-; exec sleep 60"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdout = child.stdout.take().unwrap();
        let (closed, eof) = oneshot::channel();
        let read = async move {
            stdout.read_to_end(&mut Vec::new()).await.unwrap();
            closed.send(()).unwrap();
            Ok(())
        };
        let (alive, given_up) = oneshot::channel();
        let supervisor = tokio::spawn(supervise(child, read, given_up));
        timeout(Duration::from_secs(5), eof).await.unwrap().unwrap();
        assert!(!supervisor.is_finished());

        drop(alive);
        let lost = timeout(Duration::from_secs(5), supervisor).await;
        assert!(exited(&lost.unwrap().unwrap(), |status| !status.success()));
    }

    #[tokio::test]
    async fn missing_program() {
        let launcher = Launcher::new("/missing/maa", ["worker"]);
        let result = launcher
            .launch(&testing::spec(&[]), "missing".as_ref(), drop)
            .await;
        assert!(matches!(result, Err(Error::Lost(Lost::Spawn(_)))));
    }

    #[tokio::test]
    async fn missing_library() {
        let result = launch("real").await;
        assert!(matches!(result, Err(Error::Rejected(Rejected::Core(_)))));
        let launcher = testing::launcher("real");
        let result = launcher.core_version("missing".as_ref()).await;
        assert!(matches!(result, Err(Error::Rejected(Rejected::Core(_)))));
    }

    #[tokio::test]
    async fn version() {
        let (worker, _events) = launch("fake").await.unwrap();
        assert_eq!(worker.version(), crate::fake::VERSION);
        let launcher = testing::launcher("fake");
        let version = launcher.core_version("missing".as_ref()).await.unwrap();
        assert_eq!(version, crate::fake::VERSION);
    }

    #[tokio::test]
    async fn rejected_process_ends_by_itself() {
        let dir = tempfile::tempdir().unwrap();
        let result = testing::launch_with("rejected", dir.path(), &[], Timeouts::default()).await;
        assert_rejected(result, &Rejected::VersionRemoved);
        assert!(dir.path().join("ended").exists());
    }

    fn try_lock(path: &Path) -> bool {
        File::open(path).unwrap().try_lock().is_ok()
    }

    #[tokio::test]
    async fn files_are_locked_until_the_process_ends() {
        let dir = tempfile::tempdir().unwrap();
        let locks = ["core.lock", "resource.lock"].map(|name| dir.path().join(name));
        let launch = || testing::launch_with("fake", dir.path(), &locks, Timeouts::default());

        File::create(&locks[0]).unwrap();
        assert_rejected(launch().await, &Rejected::VersionRemoved);
        let deleting = File::create(&locks[1]).unwrap();
        deleting.lock().unwrap();
        assert_rejected(launch().await, &Rejected::VersionRemoved);
        drop(deleting);

        let (mut first, _) = launch().await.unwrap();
        let (mut second, mut events) = launch().await.unwrap();
        first.shutdown().await.unwrap();
        assert!(!try_lock(&locks[1]));

        // A program started by MaaCore outlives the worker, but keeps none of its locks.
        second.connect(&connection("good")).await.unwrap();
        let start = Instant::now();
        second.start(&task("orphan")).await.unwrap();
        wait_for(&mut events, TaskChainCompleted, 1).await;
        second.kill().await;
        assert!(locks.iter().all(|path| try_lock(path)));
        assert!(start.elapsed() < testing::ORPHAN_LIFETIME);

        let (mut third, _) = launch().await.unwrap();
        third.shutdown().await.unwrap();
        assert!(locks.iter().all(|path| try_lock(path)));
    }

    #[tokio::test]
    async fn worker_ends_with_its_owner() {
        let dir = tempfile::tempdir().unwrap();
        let lock = dir.path().join("core.lock");
        File::create(&lock).unwrap();
        let launcher = testing::launcher("owner");
        let mut owner = Command::new(launcher.program)
            .args(launcher.args)
            .current_dir(dir.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();

        let wait_until = |condition: &dyn Fn() -> bool| {
            let start = Instant::now();
            while !condition() {
                assert!(start.elapsed() < Duration::from_secs(10));
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        wait_until(&|| dir.path().join("blocked").exists());
        assert!(!try_lock(&lock));
        owner.kill().await.unwrap();
        wait_until(&|| try_lock(&lock));
    }
}
