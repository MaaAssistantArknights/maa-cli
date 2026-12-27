use std::{
    io::Write,
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

use log::warn;
use maa_types::{MessageKind, primitive::AsstTaskId};
use serde_json::Value as Json;

use super::{Core, kill_this_process};
use crate::{
    CoreMessage, Frame, Rejected, Task,
    protocol::{Request, Response, Value, encode},
};

/// The interval at which to check whether MaaCore still runs a task.
const POLL: Duration = Duration::from_millis(100);
/// The time to wait for the last messages of a task that has stopped without a final message.
const SETTLE: Duration = Duration::from_millis(500);

pub(super) enum Input {
    Request(Request),
    Message(CoreMessage),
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
    /// The last problem reported since the last attempt to connect.
    problem: Option<String>,
    /// The request that waits for an `AsyncCallInfo`.
    call: Option<Call>,
    /// The task in progress.
    running: Option<Running>,
}

enum Call {
    Connect,
    Screenshot,
    Click,
}

struct Running {
    id: AsstTaskId,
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
            problem: None,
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
                Ok(Input::Message(message)) => self.message(message),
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
                self.problem = None;
                self.core.connect(&connection)?;
                self.call = Some(Call::Connect);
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
            ended: false,
            deadline: None,
        });
        Ok(())
    }

    fn message(&mut self, message: CoreMessage) {
        let details: Json = serde_json::from_str(message.details.get()).unwrap_or_default();
        match message.kind {
            MessageKind::AsyncCallInfo => {
                self.finish_call(details["details"]["ret"] == true);
                return;
            }
            MessageKind::Destroyed => return,
            MessageKind::ConnectionInfo => self.connection_info(&details),
            _ => {}
        }

        // The IDs start from 1. A missing or zero ID does not belong to a particular task.
        if let Some(id) = details["taskid"].as_i64().filter(|id| *id != 0) {
            let running = self.running.as_mut();
            let Some(running) = running.filter(|running| i64::from(running.id) == id) else {
                // A late message of an earlier task.
                return;
            };
            running.ended |= matches!(
                message.kind,
                MessageKind::AllTasksCompleted | MessageKind::TaskChainStopped
            );
        }
        self.send(&Response::Message(message), &[]);
    }

    fn connection_info(&mut self, details: &Json) {
        let what = details["what"].as_str().unwrap_or_default();
        let why = details["why"].as_str().unwrap_or_default();
        if matches!(what, "Disconnect" | "ResolutionChanged") {
            self.connected = false;
        }
        // MaaCore has given up reconnecting, but goes on with the task, which can only fail. It
        // stops by itself if the resolution changes.
        if what == "Disconnect"
            && self.running.is_some()
            && let Err(error) = self.core.stop()
        {
            warn!("Failed to stop the task: {error}");
        }
        if !why.is_empty() {
            self.problem = Some(format!("{what}: {why}"));
        } else if what == "TouchModeNotAvailable" {
            self.problem = Some(what.to_owned());
        }
    }

    /// Replies to the request that waits for the result of an asynchronous call.
    fn finish_call(&mut self, succeeded: bool) {
        let result = match self.call.take() {
            Some(Call::Connect) => {
                // Only this is reliable: MaaCore may report a failure and then try something else.
                self.connected = succeeded;
                let problem = self
                    .problem
                    .take()
                    .unwrap_or_else(|| "MaaCore gave no reason".to_owned());
                succeeded
                    .then_some(Value::Done)
                    .ok_or(Rejected::ConnectFailed(problem))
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
            self.send(&Response::Finished { connected }, &[]);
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

    use super::*;
    use crate::{fake::FakeCore, protocol, serve::message, testing};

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
                let _ = messages.send(Input::Message(message(kind, details)));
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
                Response::Message(message) => kinds.push(message.kind),
                Response::Finished { .. } => break,
            }
        }
        assert_eq!(kinds, [
            MessageKind::TaskChainStart,
            MessageKind::TaskChainCompleted,
            MessageKind::AllTasksCompleted,
        ]);
        send(Request::Shutdown);
        server.join().unwrap();
    }
}
