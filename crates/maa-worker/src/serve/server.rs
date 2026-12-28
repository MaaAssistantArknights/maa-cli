use std::{
    io::Write,
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

use log::warn;
use maa_callback::{Callback, ConnectionInfo, EventKind};
use maa_types::{MessageKind, TaskType, primitive::AsstTaskId};

use super::{Core, kill_this_process};
use crate::{
    Event, Frame, Rejected, Task,
    protocol::{Request, Response, Value, encode},
};

/// The interval at which to check whether MaaCore still runs a task.
const POLL: Duration = Duration::from_millis(100);
/// The time to wait for the last messages of a task that has stopped without a final message.
const SETTLE: Duration = Duration::from_millis(500);

pub(super) enum Input {
    Request(Request),
    Message(MessageKind, String),
}

/// The state of the worker process, which handles requests and the messages of MaaCore one after
/// the other.
///
/// This is the only place that calls MaaCore, knows its state and writes to the owner. So the owner
/// receives everything in the order in which it happened.
pub(super) struct Server<C, W> {
    core: C,
    input: Receiver<Input>,
    output: W,
    connected: bool,
    /// The request that waits for an `AsyncCallInfo`.
    call: Option<Call>,
    /// The task in progress.
    running: Option<Running>,
}

struct ConnectFailure {
    message: String,
    has_resolution_reason: bool,
}

enum Call {
    Connect(Option<ConnectFailure>),
    Screenshot,
    Click,
}

struct Running {
    id: AsstTaskId,
    kind: TaskType,
    /// Whether no other message of the task can follow once MaaCore does not run any more.
    ended: bool,
    /// The time until which to wait for the last messages. Set once MaaCore does not run any more.
    deadline: Option<Instant>,
}

impl<C: Core, W: Write> Server<C, W> {
    pub fn new(core: C, input: Receiver<Input>, output: W) -> Self {
        Self {
            core,
            input,
            output,
            connected: false,
            call: None,
            running: None,
        }
    }

    /// Handles requests and messages until a [`Request::Shutdown`].
    pub fn run(mut self) {
        loop {
            let input = match &self.running {
                Some(running) => {
                    let limit = running.deadline.map_or(POLL, |deadline| {
                        deadline.saturating_duration_since(Instant::now())
                    });
                    // Only times out once everything that has arrived is handled.
                    self.input.recv_timeout(limit)
                }
                None => self.input.recv().map_err(RecvTimeoutError::from),
            };
            match input {
                Ok(Input::Request(request)) => {
                    let last = matches!(request, Request::Shutdown);
                    match self.request(request) {
                        Ok(Some(value)) => self.reply(Ok(value), &[]),
                        Ok(None) => {}
                        Err(error) => self.reply(Err(error), &[]),
                    }
                    if last {
                        return;
                    }
                }
                Ok(Input::Message(kind, text)) => self.message(kind, &text),
                Err(RecvTimeoutError::Timeout) => {
                    if let Some(running) = &mut self.running {
                        running.ended |= running.deadline.is_some();
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.finish_task();
        }
    }

    /// Carries out a request and returns the result, or `None` if the reply follows later or not at
    /// all.
    fn request(&mut self, request: Request) -> Result<Option<Value>, Rejected> {
        match request {
            Request::Stop => self.core.stop()?,
            Request::Shutdown => return Ok(None),
            _ if self.running.is_some() => return Err(Rejected::Busy),

            Request::Connect(connection) => {
                self.connected = false;
                self.core.connect(&connection)?;
                self.call = Some(Call::Connect(None));
                return Ok(None);
            }
            Request::Screenshot => {
                self.ensure_connected()?;
                self.core.screencap()?;
                self.call = Some(Call::Screenshot);
                return Ok(None);
            }
            Request::Click { x, y } => {
                self.ensure_connected()?;
                // MaaCore would click there and report a success.
                if !(0..Frame::WIDTH).contains(&x) || !(0..Frame::HEIGHT).contains(&y) {
                    return Err(Rejected::OutsideFrame);
                }
                self.core.click(x, y)?;
                self.call = Some(Call::Click);
                return Ok(None);
            }
            Request::Check(tasks) => {
                // MaaCore only checks parameters when it adds a task.
                let invalid = tasks
                    .iter()
                    .position(|task| self.core.append(task).is_err());
                self.core.stop()?;
                if let Some(index) = invalid {
                    return Err(Rejected::InvalidTask { index });
                }
            }
            Request::Start(task) => {
                self.ensure_connected()?;
                self.start(&task)?;
            }
            Request::SetDeploymentWithPause(enabled) => {
                self.core.set_deployment_with_pause(enabled)?;
            }
        }
        Ok(Some(Value::Done))
    }

    fn ensure_connected(&self) -> Result<(), Rejected> {
        if self.connected {
            Ok(())
        } else {
            Err(Rejected::NotConnected)
        }
    }

    fn start(&mut self, task: &Task) -> Result<(), Rejected> {
        let id = self
            .core
            .append(task)
            .map_err(|_| Rejected::InvalidTask { index: 0 })?;
        if let Err(error) = self.core.start() {
            self.core.stop()?;
            return Err(error.into());
        }
        self.running = Some(Running {
            id,
            kind: task.kind,
            ended: false,
            deadline: None,
        });
        Ok(())
    }

    fn message(&mut self, kind: MessageKind, text: &str) {
        let mut event = match Callback::decode(kind, text) {
            Ok(Callback::Event(event)) => event,
            Ok(Callback::AsyncCallInfo(info)) => {
                self.finish_call(info.details.ret);
                return;
            }
            Ok(Callback::ReportRequest { task_id, request }) => {
                if self.accepts(task_id) {
                    self.send(&Response::Report(request), &[]);
                }
                return;
            }
            Ok(Callback::Destroyed) => return,
            Err(_) => {
                match kind {
                    MessageKind::AsyncCallInfo => self.finish_call(false),
                    MessageKind::ReportRequest => {
                        warn!("MaaCore requested a report in an unknown format")
                    }
                    _ => {}
                }
                return;
            }
        };
        if !self.accepts(event.task_id) {
            return;
        }
        if let Some(task) = &mut self.running
            && event.task_id.is_some()
        {
            event
                .task_chain
                .get_or_insert_with(|| task.kind.to_string());
            task.ended |= matches!(
                event.kind,
                EventKind::AllTasksCompleted { .. } | EventKind::TaskChainStopped
            );
        }
        if let EventKind::ConnectionInfo(info) = &event.kind {
            self.connection_info(info, event.why.as_deref());
        }
        self.send(&Response::Event(Event::Message(event)), &[]);
    }

    // A zero or missing ID is unassigned. Never apply late messages to a new task.
    fn accepts(&self, id: Option<AsstTaskId>) -> bool {
        id.is_none_or(|id| self.running.as_ref().is_some_and(|task| task.id == id))
    }

    fn connection_info(&mut self, event: &ConnectionInfo, why: Option<&str>) {
        if event.lost() {
            self.connected = false;
        }
        // MaaCore stops by itself if the resolution changes, but keeps running on disconnect.
        if *event == ConnectionInfo::Disconnect
            && self.running.is_some()
            && let Err(error) = self.core.stop()
        {
            warn!("Failed to stop the task: {error}");
        }
        let Some(Call::Connect(last)) = &mut self.call else {
            return;
        };
        // AdbController follows a failed resolution probe with a generic ConnectFailed.
        if matches!(event, ConnectionInfo::ConnectFailed)
            && last
                .as_ref()
                .is_some_and(|failure| failure.has_resolution_reason)
        {
            return;
        }
        if let Some(message) = event.failure(why) {
            *last = Some(ConnectFailure {
                message,
                has_resolution_reason: matches!(event, ConnectionInfo::ResolutionError)
                    && why.is_some_and(|reason| !reason.is_empty()),
            });
        }
    }

    /// Replies to the request that waits for the result of an asynchronous call.
    fn finish_call(&mut self, succeeded: bool) {
        let result = match self.call.take() {
            Some(Call::Connect(problem)) => {
                // Only this is reliable: MaaCore may report a failure and then try something else.
                self.connected = succeeded;
                succeeded.then_some(Value::Done).ok_or_else(|| {
                    let reason =
                        problem.map_or_else(|| "unknown".to_owned(), |failure| failure.message);
                    Rejected::ConnectFailed(reason)
                })
            }
            Some(Call::Screenshot) => {
                let image = succeeded
                    .then(|| self.core.image().ok().flatten())
                    .flatten();
                if let Some(png) = image {
                    self.reply(Ok(Value::Frame), &png);
                    return;
                }
                Err(Rejected::ScreenshotFailed)
            }
            Some(Call::Click) => succeeded
                .then_some(Value::Done)
                .ok_or(Rejected::ClickFailed),
            None => return,
        };
        self.reply(result, &[]);
    }

    /// Reports the end of the task once MaaCore does not run any more and its last messages have
    /// arrived, which can be a little later.
    ///
    /// Usually a final message tells that nothing else follows. There is none if the task was
    /// stopped before it began. Then the last messages get [`SETTLE`].
    fn finish_task(&mut self) {
        let Some(running) = &mut self.running else {
            return;
        };
        if running.deadline.is_none() && !self.core.running() {
            running.deadline = Some(Instant::now() + SETTLE);
        }
        if running.deadline.is_some() && running.ended {
            self.running = None;
            let connected = self.connected;
            self.send(&Response::Event(Event::Finished { connected }), &[]);
        }
    }

    fn reply(&mut self, result: Result<Value, Rejected>, data: &[u8]) {
        self.send(&Response::Reply(result), data);
    }

    fn send(&mut self, response: &Response, data: &[u8]) {
        let sent = encode(response, data).and_then(|bytes| self.output.write_all(&bytes));
        if sent.is_err() {
            // The owner is gone.
            kill_this_process();
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{io, sync::mpsc::channel, thread};

    use maa_callback::ExtraInfo;
    use serde_json::json;

    use super::*;
    use crate::{fake::FakeCore, protocol, testing};

    fn server() -> Server<FakeCore, Vec<u8>> {
        let (_sender, input) = channel();
        let core = FakeCore::init(&testing::spec(&[]), "missing".as_ref(), |_, _| {}).unwrap();
        Server::new(core, input, Vec::new())
    }

    #[test]
    fn connection_failures() {
        let mut server = server();
        for (what, why, expected) in [
            (
                "UnsupportedResolution",
                "Low screen resolution",
                "UnsupportedResolution: Low screen resolution (960 × 540)",
            ),
            (
                "ResolutionError",
                "Get resolution failed",
                "ResolutionError: Get resolution failed",
            ),
            (
                "ResolutionError",
                "",
                "ConnectFailed: Display command failed to exec",
            ),
            (
                "UnsupportedPlayTools",
                "NeedUpgrade",
                "UnsupportedPlayTools: NeedUpgrade",
            ),
            ("TouchModeNotAvailable", "", "TouchModeNotAvailable"),
            ("ConnectFailed", "Device busy", "ConnectFailed: Device busy"),
        ] {
            server.call = Some(Call::Connect(None));
            let content = json!({
                "what": what, "why": why, "uuid": "private",
                "details": {"width": 960, "height": 540, "cmd": "private"}
            });
            server.message(MessageKind::ConnectionInfo, &content.to_string());
            if what == "ResolutionError" {
                server.message(
                    MessageKind::ConnectionInfo,
                    r#"{"what":"ConnectFailed","why":"Display command failed to exec"}"#,
                );
            }
            let reply = server.output.len();
            server.finish_call(false);
            let (Response::Reply(result), _) =
                protocol::read(&mut &server.output[reply..]).unwrap()
            else {
                panic!("missing reply");
            };
            assert_eq!(result, Err(Rejected::ConnectFailed(expected.into())));
        }
    }

    #[test]
    fn route_callbacks_without_an_active_task() {
        let mut server = server();
        let mut send =
            |kind, content: serde_json::Value| server.message(kind, &content.to_string());
        send(
            MessageKind::SubTaskExtraInfo,
            json!({
                "taskid":0, "what":"AccountSwitch", "details":{"account_name":"张三"}, "uuid":"private",
            }),
        );
        send(
            MessageKind::ConnectionInfo,
            json!({"what":"UuidGot","details":{"uuid":"private"}}),
        );
        send(MessageKind::ConnectionInfo, json!({"what":"ConnectFailed"}));
        send(
            MessageKind::SubTaskExtraInfo,
            json!({"what":"FutureEvent","details":{"id":"private"}}),
        );
        send(MessageKind::Unknown(43210), json!({"account":"private"}));
        send(MessageKind::Unknown(43210), json!({"taskid":8}));
        for id in [json!(8), json!("8"), json!(null)] {
            send(
                MessageKind::SubTaskExtraInfo,
                json!({"taskid":id, "what":"UseMedicine","details":{"count":"private"}}),
            );
        }
        send(
            MessageKind::SubTaskExtraInfo,
            json!({"what":"UseMedicine","details":{"count":"private"}}),
        );
        send(
            MessageKind::SubTaskError,
            json!({"what":"CopilotFileReadError","taskid":8}),
        );
        send(MessageKind::ReportRequest, json!({"headers":"private"}));
        send(
            MessageKind::ReportRequest,
            json!({
                "subtask":"ReportToYituliu","url":"https://example.invalid","headers":{},"body":"private"
            }),
        );

        let mut reader = server.output.as_slice();
        for expected in [
            EventKind::SubTaskExtraInfo(ExtraInfo::AccountSwitch {
                account_name: "张三".into(),
            }),
            EventKind::ConnectionInfo(ConnectionInfo::UuidGot),
            EventKind::ConnectionInfo(ConnectionInfo::ConnectFailed),
            EventKind::Unknown {
                kind: MessageKind::SubTaskExtraInfo,
                what: Some("FutureEvent".into()),
            },
            EventKind::Unknown {
                kind: MessageKind::Unknown(43210),
                what: None,
            },
            EventKind::Malformed(MessageKind::SubTaskExtraInfo),
        ] {
            let (Response::Event(Event::Message(event)), _) = protocol::read(&mut reader).unwrap()
            else {
                panic!("expected an unassigned event");
            };
            assert_eq!(event.task_id, None);
            assert_eq!(event.kind, expected);
        }
        let (Response::Report(request), _) = protocol::read(&mut reader).unwrap() else {
            panic!("missing private request");
        };
        assert_eq!(request.body, "private");
        assert_eq!(reader, b"");
    }

    /// The owner reads so slowly that MaaCore has long stopped when its last messages are written.
    #[test]
    fn slow_output_loses_no_message() {
        struct SlowOutput(io::PipeWriter);

        impl Write for SlowOutput {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                thread::sleep(SETTLE);
                self.0.write(bytes)
            }

            fn flush(&mut self) -> io::Result<()> {
                self.0.flush()
            }
        }

        let (inputs, input) = channel();
        let messages = inputs.clone();
        let core = FakeCore::init(
            &testing::spec(&[]),
            "missing".as_ref(),
            move |kind, details| {
                let _ = messages.send(Input::Message(kind, details.unwrap_or_default().to_owned()));
            },
        );
        let (mut reader, writer) = io::pipe().unwrap();
        let server = Server::new(core.unwrap(), input, SlowOutput(writer));
        let server = thread::spawn(|| server.run());

        let send = |request| inputs.send(Input::Request(request)).unwrap();
        send(Request::Connect(testing::connection("good")));
        let connected = protocol::read(&mut reader).unwrap().0;
        assert!(matches!(connected, Response::Reply(Ok(Value::Done))));
        send(Request::Start(testing::task("a")));
        let mut kinds = Vec::new();
        loop {
            match protocol::read(&mut reader).unwrap().0 {
                Response::Reply(reply) => drop(reply.unwrap()),
                Response::Event(Event::Message(event)) => {
                    assert_eq!(event.task_chain.as_deref(), Some("Custom"));
                    kinds.push(event.kind);
                }
                Response::Event(Event::Finished { .. }) => break,
                Response::Report(_) => panic!("unexpected report"),
            }
        }
        assert_eq!(kinds, [
            EventKind::TaskChainStart,
            EventKind::TaskChainCompleted,
            EventKind::AllTasksCompleted {
                finished_tasks: vec![]
            },
        ]);
        send(Request::Shutdown);
        server.join().unwrap();
    }
}
