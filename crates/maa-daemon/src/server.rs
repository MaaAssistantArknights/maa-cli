use std::{pin::pin, sync::Arc, time::Duration};

use base64::prelude::{BASE64_STANDARD, Engine as _};
use log::{debug, warn};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    select,
    sync::{mpsc, watch},
    task::JoinSet,
    time::{sleep, timeout},
};

use crate::{
    Daemon, Listener, Notifications, Result, RunId, RunInfo, Submission, SubmittedRun,
    protocol::{
        Click, Empty, Hello, HelloResult, INVALID_REQUEST, MAX_LENGTH, METHOD_NOT_FOUND,
        PARSE_ERROR, PROTOCOL, Request, RpcError, Run, Screenshot, ScreenshotResult, notification,
        response,
    },
};

/// The time for clients to receive the last messages at the end.
const FAREWELL: Duration = Duration::from_secs(5);
/// The number of encoded messages that wait for a slow client. All other ones are only encoded once
/// they can be sent, so they do not take up memory.
const PENDING: usize = 16;

/// Serves clients until shutdown is requested by `shutdown` or a client.
///
/// Clients can still follow their runs until these have ended. `name` is the name and version of
/// this program, for example `maa-cli/0.8.0`.
pub async fn serve(
    daemon: Daemon,
    mut listener: Listener,
    name: &str,
    shutdown: impl Future<Output = ()>,
) {
    let daemon = Arc::new(daemon);
    let name: Arc<str> = name.into();
    let (closing, closed) = watch::channel(false);
    let mut connections = JoinSet::new();
    let mut end = pin!(async {
        select! {
            () = shutdown => {}
            () = daemon.restart_requested.notified() => {}
        }
        daemon.shutdown().await;
    });
    loop {
        select! {
            () = &mut end => break,
            stream = listener.accept() => match stream {
                Ok(stream) => {
                    let connection = Connection {
                        daemon: daemon.clone(),
                        name: name.clone(),
                        client: None,
                    };
                    connections.spawn(connection.serve(stream, closed.clone()));
                }
                Err(error) => {
                    // There may be too many open files.
                    warn!("Failed to accept a client: {error}");
                    sleep(Duration::from_millis(100)).await;
                }
            },
            Some(_) = connections.join_next() => {}
        }
    }
    closing.send_replace(true);
    let farewell = async { while connections.join_next().await.is_some() {} };
    let _ = timeout(FAREWELL, farewell).await;
}

struct Connection {
    daemon: Arc<Daemon>,
    name: Arc<str>,
    /// The client, once it has introduced itself.
    client: Option<Client>,
}

struct Client {
    name: String,
    /// Whether it uses the same version of the protocol.
    compatible: bool,
}

/// The sender of encoded messages to the client.
type Output = mpsc::Sender<String>;

impl Connection {
    /// Serves the client until it disconnects, which cancels its runs.
    async fn serve(self, stream: impl AsyncRead + AsyncWrite, closing: watch::Receiver<bool>) {
        let (reader, mut writer) = tokio::io::split(stream);
        let (output, mut messages) = mpsc::channel::<String>(PENDING);
        let mut writing = pin!(async {
            while let Some(message) = messages.recv().await {
                if let Err(error) = writer.write_all(message.as_bytes()).await {
                    debug!("Failed to send a message to a client: {error}");
                    return;
                }
            }
        });
        select! {
            () = &mut writing => return,
            () = self.read(reader, output, closing) => {}
        }
        let _ = timeout(FAREWELL, writing).await;
    }

    async fn read(
        mut self,
        reader: impl AsyncRead + Unpin,
        output: Output,
        mut closing: watch::Receiver<bool>,
    ) {
        let mut reader = BufReader::new(reader).take(MAX_LENGTH);
        let mut line = Vec::new();
        // They own the runs and subscriptions of the client, so these end with the connection.
        let mut tasks = JoinSet::new();
        loop {
            select! {
                result = reader.read_until(b'\n', &mut line) => {
                    if let Err(error) = result {
                        debug!("Failed to receive a message from a client: {error}");
                        return;
                    }
                    if line.last() != Some(&b'\n') {
                        if !line.is_empty() {
                            debug!("A message from a client is incomplete or too long");
                        }
                        return;
                    }
                    self.handle(&line, &output, &mut tasks).await;
                    line.clear();
                    reader.set_limit(MAX_LENGTH);
                }
                Some(_) = tasks.join_next() => {}
                () = async { let _ = closing.wait_for(|closing| *closing).await; } => {
                    // All runs have finished, so the subscriptions end as well.
                    while tasks.join_next().await.is_some() {}
                    return;
                }
            }
        }
    }

    async fn handle(&mut self, line: &[u8], output: &Output, tasks: &mut JoinSet<()>) {
        let request: Request = match serde_json::from_slice(line) {
            Ok(request) => request,
            Err(error) => {
                let code = if error.is_data() {
                    INVALID_REQUEST
                } else {
                    PARSE_ERROR
                };
                let error = RpcError::new(code, &error);
                let _ = output.send(response::<Empty>(&().into(), Err(error))).await;
                return;
            }
        };
        let id = &request.id;
        let answer = match &*request.method {
            "hello" => response(id, self.hello(&request)),
            "daemon.restart" => response(id, self.restart(&request)),
            "run.list" => response(id, self.list(&request)),
            "run.cancel" => response(id, self.cancel(&request)),
            "run.submit" => match self.submit(&request) {
                Ok(run) => {
                    let (id, output) = (id.clone(), output.clone());
                    tasks.spawn(async move {
                        match run.await {
                            Ok(mut run) => {
                                let answer = response(&id, Ok(&*run.info));
                                let _ = output.send(answer).await;
                                forward(run.info.id, &mut run.notifications, &output).await;
                            }
                            Err(error) => {
                                let answer = response::<Empty>(&id, Err(error.into()));
                                let _ = output.send(answer).await;
                            }
                        }
                    });
                    return;
                }
                Err(error) => response::<Empty>(id, Err(error)),
            },
            "run.subscribe" => match self.subscribe(&request) {
                Ok((info, mut notifications)) => {
                    let output = output.clone();
                    let answer = response(id, Ok(&*info));
                    tasks.spawn(async move {
                        let _ = output.send(answer).await;
                        forward(info.id, &mut notifications, &output).await;
                    });
                    return;
                }
                Err(error) => response::<Empty>(id, Err(error)),
            },
            "device.screenshot" | "device.click" => match self.operate(&request, output, tasks) {
                Ok(()) => return,
                Err(error) => response::<Empty>(id, Err(error)),
            },
            method => response::<Empty>(
                id,
                self.compatible_client().and_then(|_| {
                    let message = format!("there is no method `{method}`");
                    Err(RpcError::new(METHOD_NOT_FOUND, &message))
                }),
            ),
        };
        // If this fails, the connection is about to end.
        let _ = output.send(answer).await;
    }

    fn operate(
        &self,
        request: &Request,
        output: &mpsc::Sender<String>,
        tasks: &mut JoinSet<()>,
    ) -> Result<(), RpcError> {
        self.compatible_client()?;
        let (id, output) = (request.id.clone(), output.clone());
        if request.method == "device.screenshot" {
            let Screenshot { device } = request.params()?;
            let result = self.daemon.screenshot(device);
            tasks.spawn(async move {
                let answer = result.await.map(|png| ScreenshotResult {
                    png: BASE64_STANDARD.encode(png),
                });
                let answer = response(&id, answer.map_err(Into::into));
                let _ = output.send(answer).await;
            });
        } else {
            let Click { device, x, y } = request.params()?;
            let result = self.daemon.click(device, x, y);
            tasks.spawn(async move {
                let answer = result.await.map(|()| Empty {});
                let answer = response(&id, answer.map_err(Into::into));
                let _ = output.send(answer).await;
            });
        }
        Ok(())
    }

    fn hello(&mut self, request: &Request) -> Result<HelloResult, RpcError> {
        let hello: Hello = request.params()?;
        if self.daemon.restarting() {
            return Err(crate::Error::Restarting.into());
        }
        self.client = Some(Client {
            name: hello.client,
            compatible: hello.protocol == PROTOCOL,
        });
        Ok(HelloResult {
            protocol: PROTOCOL,
            server: self.name.to_string(),
        })
    }

    /// Returns the client if it has introduced itself.
    fn client(&self) -> Result<&Client, RpcError> {
        let error = || RpcError::new(INVALID_REQUEST, &"`hello` must be the first request");
        self.client.as_ref().ok_or_else(error)
    }

    /// Returns the client if it can use all methods.
    fn compatible_client(&self) -> Result<&Client, RpcError> {
        let client = self.client()?;
        if client.compatible {
            Ok(client)
        } else {
            Err(RpcError::protocol_mismatch())
        }
    }

    fn restart(&self, request: &Request) -> Result<Empty, RpcError> {
        self.client()?;
        let Empty {} = request.params()?;
        self.daemon.restart()?;
        Ok(Empty {})
    }

    fn list(&self, request: &Request) -> Result<Vec<Arc<RunInfo>>, RpcError> {
        self.client()?;
        let Empty {} = request.params()?;
        Ok(self.daemon.list())
    }

    fn cancel(&self, request: &Request) -> Result<Empty, RpcError> {
        self.client()?;
        let Run { id } = request.params()?;
        self.daemon.cancel(id)?;
        Ok(Empty {})
    }

    fn submit(
        &self,
        request: &Request,
    ) -> Result<impl Future<Output = Result<SubmittedRun>> + Send + use<>, RpcError> {
        let client = self.compatible_client()?;
        let submission: Submission = request.params()?;
        Ok(self.daemon.submit(&client.name, submission))
    }

    fn subscribe(&self, request: &Request) -> Result<(Arc<RunInfo>, Notifications), RpcError> {
        self.compatible_client()?;
        let Run { id } = request.params()?;
        Ok(self.daemon.subscribe(id)?)
    }
}

/// Sends the notifications about a run to the client until the run has ended.
async fn forward(id: RunId, notifications: &mut Notifications, output: &Output) {
    while let Some(event) = notifications.recv().await {
        if output.send(notification(id, &event)).await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::{Value, json};
    use tokio::io::{Lines, ReadHalf, WriteHalf};

    use super::*;
    use crate::{protocol::INVALID_PARAMS, socket::connect, testing::Server};

    impl Server {
        async fn connect(&self) -> Client<impl AsyncRead + AsyncWrite + use<>> {
            let stream = connect(self.state_dir.path()).await.unwrap().unwrap();
            let (reader, writer) = tokio::io::split(stream);
            Client {
                messages: BufReader::new(reader).lines(),
                writer,
                last_id: 0,
            }
        }

        /// Connects and introduces a client with the same version of the protocol.
        async fn client(&self) -> Client<impl AsyncRead + AsyncWrite + use<>> {
            let mut client = self.connect().await;
            client.hello(PROTOCOL).await;
            client
        }

        fn submission(&self, task: &str) -> Value {
            let submission = self.program.submission("a", task);
            serde_json::to_value(submission).unwrap()
        }
    }

    /// A client that knows nothing but JSON.
    struct Client<T> {
        messages: Lines<BufReader<ReadHalf<T>>>,
        writer: WriteHalf<T>,
        last_id: u64,
    }

    impl<T: AsyncRead + AsyncWrite> Client<T> {
        async fn send(&mut self, line: &str) {
            let line = format!("{line}\n");
            self.writer.write_all(line.as_bytes()).await.unwrap();
        }

        async fn receive(&mut self) -> Option<Value> {
            let line = self.messages.next_line().await.unwrap()?;
            let message: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(message["jsonrpc"], "2.0");
            Some(message)
        }

        /// Sends a request, and returns the result or the error. Skips notifications.
        async fn request(&mut self, method: &str, params: Value) -> Result<Value, Value> {
            self.last_id += 1;
            let id = self.last_id;
            let request = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
            self.send(&request.to_string()).await;
            loop {
                let mut answer = self.receive().await.unwrap();
                if answer["id"] != id {
                    assert!(answer.get("id").is_none());
                    continue;
                }
                return match answer.get("error") {
                    Some(error) => Err(error.clone()),
                    None => Ok(answer["result"].take()),
                };
            }
        }

        async fn hello(&mut self, protocol: u32) {
            let params = json!({"protocol": protocol, "client": "test/1.0"});
            let answer = self.request("hello", params).await.unwrap();
            assert_eq!(
                answer,
                json!({"protocol": PROTOCOL, "server": "server/1.0"})
            );
        }

        /// Receives the notifications about a run until its end, and returns them.
        async fn follow(&mut self) -> Vec<Value> {
            let mut notifications = Vec::new();
            loop {
                let notification = self.receive().await.unwrap();
                let finished = notification["params"]["finished"] == true;
                notifications.push(notification);
                if finished {
                    return notifications;
                }
            }
        }

        /// Waits until the task of the run is running.
        async fn wait_for_task(&mut self) {
            loop {
                let run = &self.receive().await.unwrap()["params"];
                if run.pointer("/status/sessions/0/tasks/0/state") == Some(&json!("running")) {
                    return;
                }
            }
        }

        async fn list(&mut self) -> Vec<Value> {
            match self.request("run.list", json!({})).await.unwrap() {
                Value::Array(runs) => runs,
                runs => panic!("not an array: {runs}"),
            }
        }
    }

    fn outcome(run: &Value) -> &str {
        run.pointer("/status/phase/finished")
            .unwrap()
            .as_str()
            .unwrap()
    }

    #[tokio::test]
    async fn run_with_its_notifications() {
        let server = Server::start();
        let mut client = server.client().await;
        let submission = server.submission("x");
        let run = client.request("run.submit", submission).await.unwrap();
        assert_eq!((&run["id"], &run["finished"]), (&json!(1), &json!(false)));
        assert_eq!(run["client"], "test/1.0");
        let notifications = client.follow().await;
        let last = notifications.last().unwrap();
        assert_eq!(last["method"], "run.updated");
        assert_eq!(outcome(&last["params"]), "succeeded");
        let message = notifications
            .iter()
            .find(|notification| notification["method"] == "run.message")
            .unwrap();
        assert_eq!(
            message["params"],
            json!({
                "id": 1, "at": {"session": 0, "task": 0}, "message": {"type":"task_chain_start", "task_id":2, "task_chain":"Custom"}
            })
        );

        // Another client can see it, but receives no more notifications.
        let mut other = server.client().await;
        assert_eq!(other.list().await, [last["params"].clone()]);
        let run = other.request("run.subscribe", json!({"id": 1})).await;
        assert_eq!(run.unwrap(), last["params"]);
        server.stop().await;
        assert_eq!(other.receive().await, None);
    }

    #[tokio::test]
    async fn runs_end_with_the_connection() {
        let server = Server::start();
        let mut client = server.client().await;
        for _ in 0..2 {
            let submission = server.submission("long");
            client.request("run.submit", submission).await.unwrap();
        }
        let mut observer = server.client().await;
        let mut other = server.client().await;
        for client in [&mut observer, &mut other] {
            let run = client.request("run.subscribe", json!({"id": 1})).await;
            assert_eq!(run.unwrap()["finished"], false);
        }
        client.wait_for_task().await;
        // Only the one that has submitted them matters.
        drop(other);
        assert_eq!(observer.list().await[0]["finished"], false);
        drop(client);
        let last = observer.follow().await.pop().unwrap();
        assert_eq!(outcome(&last["params"]), "cancelled");
        let runs = observer.list().await;
        assert_eq!(
            runs.iter().map(outcome).collect::<Vec<_>>(),
            ["cancelled"; 2]
        );
        server.stop().await;
    }

    #[tokio::test]
    async fn operations_outlive_the_connection() {
        let server = Server::start();
        let mut client = server.client().await;
        let device = server.program.spec("a");
        let click = json!({"device": device, "x": 640, "y": 360});
        let request = json!({"jsonrpc": "2.0", "id": 2, "method": "device.click", "params": click});
        client.send(&request.to_string()).await;
        drop(client);
        crate::testing::wait_until(|| server.program.count_calls("a", "click 640 360") == 1).await;
        let mut other = server.client().await;
        let answer = other
            .request("device.screenshot", json!({"device": device}))
            .await;
        assert_eq!(answer.unwrap(), json!({"png": "iVBORw0KGgoA/w=="}));
        assert_eq!(server.program.count_calls("a", "load"), 1);
        server.stop().await;
    }

    #[tokio::test]
    async fn other_version_of_the_protocol() {
        let server = Server::start();
        let mut client = server.client().await;
        let submission = server.submission("long");
        client.request("run.submit", submission).await.unwrap();

        let mut other = server.connect().await;
        other.hello(PROTOCOL + 1).await;
        let methods = [
            "run.submit",
            "run.subscribe",
            "device.screenshot",
            "device.click",
        ];
        for method in methods {
            let error = other.request(method, json!({"id": 1})).await.unwrap_err();
            assert_eq!(error["data"], "protocol_mismatch");
        }
        // These must never change.
        let run = other.list().await.remove(0);
        assert_eq!(run["id"], 1);
        assert_eq!(run["name"], "test");
        assert_eq!(run["device"], "a");
        assert_eq!(run["finished"], false);
        let answer = other.request("run.cancel", json!({"id": 1})).await;
        assert_eq!(answer.unwrap(), json!({}));
        let last = client.follow().await.pop().unwrap();
        assert_eq!(outcome(&last["params"]), "cancelled");
        server.stop().await;
    }

    #[tokio::test]
    async fn restart_after_replacement() {
        use std::fs;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("maa");
        fs::write(&path, "old").unwrap();
        let server = Server::start_with(|mut executor| {
            executor.launcher = maa_worker::Launcher::new(&path, ["worker"]);
            Daemon::new(executor, Duration::ZERO).managed().unwrap()
        });
        let mut client = server.connect().await;
        client.hello(PROTOCOL + 1).await;
        for reason in ["not been replaced", "no longer available"] {
            let error = client
                .request("daemon.restart", json!({}))
                .await
                .unwrap_err();
            assert_eq!(error["data"], "restart_refused");
            assert!(error["message"].as_str().unwrap().contains(reason));
            if path.exists() {
                fs::rename(&path, dir.path().join("old")).unwrap();
            }
        }
        fs::write(path, "new").unwrap();
        assert_eq!(
            client.request("daemon.restart", json!({})).await,
            Ok(json!({}))
        );
        assert_eq!(client.receive().await, None);
    }

    #[tokio::test]
    async fn invalid_requests() {
        let server = Server::start();
        let mut client = server.connect().await;
        let error = client
            .request("daemon.restart", json!({}))
            .await
            .unwrap_err();
        assert_eq!(error["code"], INVALID_REQUEST);
        let error = client.request("run.list", json!({})).await.unwrap_err();
        assert_eq!(error["code"], INVALID_REQUEST);
        client.hello(PROTOCOL).await;
        for (line, code) in [("{", PARSE_ERROR), (r#"{"method": "x"}"#, INVALID_REQUEST)] {
            client.send(line).await;
            let answer = client.receive().await.unwrap();
            assert_eq!(answer["id"], Value::Null);
            assert_eq!(answer["error"]["code"], code);
        }

        let mut unknown_field = server.submission("x");
        unknown_field["device"]["unknown"] = json!(true);
        let mut relative_path = server.submission("x");
        relative_path["device"]["core"]["library"] = json!("core/library");
        let device = server.program.spec("a");
        for (method, params, code, data) in [
            (
                "device.screenshot",
                json!({"device": device, "x": 1}),
                INVALID_PARAMS,
                json!(null),
            ),
            (
                "device.click",
                json!({"device": device, "x": 1280, "y": 0}),
                -32000,
                json!("device_failed"),
            ),
            (
                "daemon.restart",
                json!({"force":true}),
                INVALID_PARAMS,
                json!(null),
            ),
            (
                "daemon.restart",
                json!({}),
                -32000,
                json!("restart_refused"),
            ),
            ("x", json!({}), METHOD_NOT_FOUND, json!(null)),
            ("run.submit", unknown_field, INVALID_PARAMS, json!(null)),
            ("run.submit", relative_path, -32000, json!("invalid_spec")),
            ("run.list", json!({"id": 1}), INVALID_PARAMS, json!(null)),
            ("run.cancel", json!({"id": 1}), -32000, json!("not_found")),
            (
                "run.subscribe",
                json!({"id": 1}),
                -32000,
                json!("not_found"),
            ),
        ] {
            let error = client.request(method, params).await.unwrap_err();
            assert_eq!((&error["code"], &error["data"]), (&json!(code), &data));
        }
        assert!(client.list().await.is_empty());
        server.stop().await;
    }

    #[tokio::test]
    async fn shutdown_while_clients_are_connected() {
        let server = Server::start();
        let mut client = server.client().await;
        let _idle = server.client().await;
        let submission = server.submission("long");
        client.request("run.submit", submission).await.unwrap();
        client.wait_for_task().await;
        server.stop().await;
        let last = client.follow().await.pop().unwrap();
        assert_eq!(outcome(&last["params"]), "cancelled");
        assert_eq!(client.receive().await, None);
    }
}
