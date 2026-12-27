use std::{io, path::Path, sync::Arc, time::Duration};

use base64::prelude::{BASE64_STANDARD, Engine as _};
use maa_run_types::DeviceSpec;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::value::RawValue;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, ReadHalf, WriteHalf},
    time::timeout,
};

use crate::{
    Notification, PROTOCOL, RunId, RunInfo, Submission,
    protocol::{
        Answer, Click, Empty, Hello, HelloResult, Lagged, Run, Screenshot, ScreenshotResult,
        request,
    },
    socket::{self, ClientStream},
};

/// The time that the daemon may take to answer, unless it has to open a device before.
const ANSWER_LIMIT: Duration = Duration::from_secs(10);

/// An error returned by a [`Client`].
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("the connection to the daemon has failed")]
    Connection(#[from] io::Error),
    #[error("the daemon belongs to {0}, restart it to use this version")]
    OtherVersion(String),
    #[error("{0}")]
    Refused(String),
    #[error("the daemon is restarting")]
    Restarting,
}

type Result<T, E = ClientError> = std::result::Result<T, E>;

/// A connection to the daemon of another process.
///
/// All methods return [`ClientError::Connection`] if the connection fails or there is no answer in
/// time. After that, or if the future of a method is dropped, the connection must not be used
/// any more. A daemon that is restarting returns [`ClientError::Restarting`]. Other refusals
/// are reported as [`ClientError::Refused`].
pub struct Client {
    reader: BufReader<ReadHalf<ClientStream>>,
    writer: WriteHalf<ClientStream>,
    /// The part of the next message that has been received so far.
    line: Vec<u8>,
    last_id: u64,
    server: String,
    protocol: u32,
}

impl Client {
    /// Connects to the daemon that uses this state directory.
    ///
    /// `name` is the name and version of this program, for example `maa-cli/0.8.0`. Returns `None`
    /// if there is no daemon. With another protocol version, only [`restart`](Self::restart)
    /// is available. All other methods return [`ClientError::OtherVersion`].
    ///
    /// # Errors
    ///
    /// Fails if a daemon may be running but does not answer the greeting successfully.
    pub async fn connect(state_dir: &Path, name: &str) -> Result<Option<Self>> {
        in_time(async {
            let Some(stream) = socket::connect(state_dir).await? else {
                return Ok(None);
            };
            let (reader, writer) = tokio::io::split(stream);
            let mut client = Self {
                reader: BufReader::new(reader),
                writer,
                line: Vec::new(),
                last_id: 0,
                server: String::new(),
                protocol: PROTOCOL,
            };
            let hello = Hello {
                protocol: PROTOCOL,
                client: name.to_owned(),
            };
            let HelloResult { protocol, server } = client.request("hello", &hello).await?;
            client.protocol = protocol;
            client.server = server;
            Ok(Some(client))
        })
        .await
    }

    /// Returns the name and version of the program that the daemon belongs to.
    pub fn server(&self) -> &str {
        &self.server
    }

    /// Returns whether this client and the daemon use the same protocol version.
    pub fn is_compatible(&self) -> bool {
        self.protocol == PROTOCOL
    }

    /// Asks the daemon to exit so the service manager can start the updated program.
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::Refused`] if the daemon cannot restart or
    /// [`ClientError::Restarting`] if another client already requested it.
    pub async fn restart(&mut self) -> Result<()> {
        let Empty {} = in_time(self.request("daemon.restart", &Empty {})).await?;
        Ok(())
    }

    /// Returns all runs that have not finished and the last ones that have, in the order of their
    /// IDs.
    pub async fn runs(&mut self) -> Result<Vec<RunInfo>> {
        in_time(self.request("run.list", &Empty {})).await
    }

    /// Requests a run to stop, and returns immediately.
    pub async fn cancel(&mut self, id: RunId) -> Result<()> {
        let Empty {} = in_time(self.request("run.cancel", &Run { id })).await?;
        Ok(())
    }

    /// Takes a new screenshot as PNG without starting the environment or the game.
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::Refused`] if the device is in use or the operation fails.
    ///
    /// # Cancel safety
    ///
    /// Closing the connection does not cancel an operation that the daemon has accepted.
    pub async fn screenshot(&mut self, device: DeviceSpec) -> Result<Vec<u8>> {
        let ScreenshotResult { png } = self
            .request("device.screenshot", &Screenshot { device })
            .await?;
        Ok(BASE64_STANDARD.decode(png).map_err(io::Error::other)?)
    }

    /// Clicks a pixel of the screenshot. Reconnecting may repeat the click.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`screenshot`](Self::screenshot).
    ///
    /// # Cancel safety
    ///
    /// Closing the connection does not cancel a click that the daemon has accepted.
    pub async fn click(&mut self, device: DeviceSpec, x: i32, y: i32) -> Result<()> {
        let Empty {} = self
            .request("device.click", &Click { device, x, y })
            .await?;
        Ok(())
    }

    /// Submits a run and follows it. It is cancelled if the returned value or the future is
    /// dropped, unless it is [detached](Submission::detached).
    ///
    /// The daemon can take a while to answer if the run must not wait for its device, because it
    /// opens the device before.
    pub async fn submit(mut self, submission: &Submission) -> Result<RemoteRun> {
        let info = self.request("run.submit", submission).await?;
        Ok(RemoteRun::new(self, info))
    }

    /// Follows a run, which continues when the returned value is dropped.
    pub async fn subscribe(mut self, id: RunId) -> Result<RemoteRun> {
        let info = in_time(self.request("run.subscribe", &Run { id })).await?;
        Ok(RemoteRun::new(self, info))
    }

    /// Sends a request and waits for the answer.
    async fn request<T: DeserializeOwned>(
        &mut self,
        method: &str,
        params: &impl Serialize,
    ) -> Result<T> {
        if !self.is_compatible() && method != "daemon.restart" {
            return Err(ClientError::OtherVersion(self.server.clone()));
        }
        self.send(method, params).await?;
        loop {
            let answer = self.receive().await?;
            if answer.id == Some(self.last_id) {
                if let Some(error) = answer.error {
                    if error.data.as_deref() == Some("restarting") {
                        return Err(ClientError::Restarting);
                    }
                    return Err(ClientError::Refused(error.message));
                }
                return Ok(parse(answer.result)?);
            }
        }
    }

    async fn send(&mut self, method: &str, params: &impl Serialize) -> io::Result<()> {
        self.last_id += 1;
        let request = request(self.last_id, method, params);
        self.writer.write_all(request.as_bytes()).await?;
        self.writer.flush().await
    }

    /// Receives the next message. Nothing is lost if the future is dropped.
    async fn receive(&mut self) -> io::Result<Answer> {
        self.reader.read_until(b'\n', &mut self.line).await?;
        if self.line.last() != Some(&b'\n') {
            let message = "the daemon has closed the connection";
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, message));
        }
        let message = serde_json::from_slice(&self.line)?;
        self.line.clear();
        Ok(message)
    }
}

/// A run in the daemon of another process.
pub struct RemoteRun {
    /// The state of the run when it was submitted or subscribed to.
    pub info: Arc<RunInfo>,
    client: Client,
    finished: bool,
}

impl RemoteRun {
    fn new(client: Client, info: RunInfo) -> Self {
        Self {
            finished: info.finished,
            info: Arc::new(info),
            client,
        }
    }

    /// Receives the next notification.
    ///
    /// Returns `None` after the one with the finished run, or right away if the run had already
    /// finished before.
    ///
    /// # Errors
    ///
    /// Returns [`ClientError::Connection`] if the connection has ended before the run. The result
    /// of the run is unknown then.
    ///
    /// # Cancel safety
    ///
    /// This method is cancel safe. No notification is lost if the future is dropped.
    pub async fn recv(&mut self) -> Result<Option<Notification>> {
        while !self.finished {
            let message = self.client.receive().await?;
            return Ok(Some(match message.method.as_deref() {
                Some("run.updated") => {
                    let info: Arc<RunInfo> = parse(message.params)?;
                    self.finished = info.finished;
                    Notification::Updated(info)
                }
                Some("run.message") => Notification::Message(parse(message.params)?),
                Some("run.lagged") => {
                    let Lagged { count, .. } = parse(message.params)?;
                    Notification::Lagged(count)
                }
                // Either the answer to `cancel`, or something that was added later.
                _ => continue,
            }));
        }
        Ok(None)
    }

    /// Requests the run to stop, and returns immediately. The notifications continue until the run
    /// has ended.
    pub async fn cancel(&mut self) -> Result<()> {
        let id = self.info.id;
        Ok(self.client.send("run.cancel", &Run { id }).await?)
    }
}

fn parse<T: DeserializeOwned>(value: Option<Box<RawValue>>) -> io::Result<T> {
    let json = value.as_ref().map_or("null", |value| value.get());
    Ok(serde_json::from_str(json)?)
}

async fn in_time<T>(answer: impl Future<Output = Result<T>>) -> Result<T> {
    timeout(ANSWER_LIMIT, answer).await.unwrap_or_else(|_| {
        let message = "the daemon does not answer";
        Err(io::Error::new(io::ErrorKind::TimedOut, message).into())
    })
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_run_types::{Outcome, Phase};

    use super::*;
    use crate::{
        Listener, WhenBusy,
        testing::{Server, outcome},
    };

    async fn connect(state_dir: &Path) -> Client {
        let client = Client::connect(state_dir, "test/1.0").await.unwrap();
        client.unwrap()
    }

    async fn finish(run: &mut RemoteRun) -> Arc<RunInfo> {
        let mut last = None;
        while let Some(notification) = run.recv().await.unwrap() {
            if let Notification::Updated(info) = notification {
                last = Some(info);
            }
        }
        last.unwrap()
    }

    #[tokio::test]
    async fn operations_in_the_daemon() {
        let server = Server::start();
        let mut client = connect(server.state_dir.path()).await;
        let spec = server.program.spec("a");
        let png = client.screenshot(spec.clone()).await.unwrap();
        assert_eq!(png, maa_worker::fake::IMAGE);
        client.click(spec, 640, 360).await.unwrap();
        assert!(client.runs().await.unwrap().is_empty());
        assert_eq!(server.program.count_calls("a", "connect"), 1);
        assert_eq!(server.program.count_calls("a", "click 640 360"), 1);
        server.stop().await;
    }

    #[tokio::test]
    async fn run_in_the_daemon() {
        let server = Server::start();
        let other_dir = server.program.dir.path();
        assert!(Client::connect(other_dir, "x").await.unwrap().is_none());
        let dir = server.state_dir.path();
        let mut client = connect(dir).await;
        assert_eq!(client.server(), "server/1.0");
        assert!(client.runs().await.unwrap().is_empty());
        let error = client.cancel(1).await.unwrap_err();
        assert_eq!(error.to_string(), "there is no run 1");

        let mut run = client
            .submit(&server.program.submission("a", "x"))
            .await
            .unwrap();
        assert_eq!((run.info.id, &*run.info.client), (1, "test/1.0"));
        let mut messages = 0;
        let info = loop {
            match run.recv().await.unwrap().unwrap() {
                Notification::Updated(info) if info.finished => break info,
                Notification::Message(_) => messages += 1,
                _ => {}
            }
        };
        assert!(messages > 0);
        assert_eq!(info.status.phase, Phase::Finished(Outcome::Succeeded));
        assert!(run.recv().await.unwrap().is_none());

        let mut client = connect(dir).await;
        assert_eq!(client.runs().await.unwrap(), [(*info).clone()]);
        // Nothing happens any more in a run that has finished.
        let mut run = client.subscribe(1).await.unwrap();
        assert_eq!(run.info, info);
        assert!(run.recv().await.unwrap().is_none());
        server.stop().await;
    }

    #[tokio::test]
    async fn run_ends_with_the_submitter() {
        let server = Server::start();
        let dir = server.state_dir.path();
        let mut submission = server.program.submission("a", "long");
        let mut run = connect(dir).await.submit(&submission).await.unwrap();
        let mut follower = connect(dir).await.subscribe(1).await.unwrap();
        run.cancel().await.unwrap();
        assert_eq!(outcome(&finish(&mut run).await), Outcome::Cancelled);
        assert_eq!(outcome(&finish(&mut follower).await), Outcome::Cancelled);

        let run = connect(dir).await.submit(&submission).await.unwrap();
        drop(connect(dir).await.subscribe(2).await.unwrap());
        let mut follower = connect(dir).await.subscribe(2).await.unwrap();
        assert!(!follower.info.finished);
        drop(run);
        assert_eq!(outcome(&finish(&mut follower).await), Outcome::Cancelled);

        submission.detached = true;
        for (id, when_busy) in [(3, WhenBusy::Queue), (4, WhenBusy::Fail)] {
            submission.when_busy = when_busy;
            drop(connect(dir).await.submit(&submission).await.unwrap());
            let mut follower = connect(dir).await.subscribe(id).await.unwrap();
            // The daemon notices the end of the connection long before this.
            let end = timeout(Duration::from_millis(200), finish(&mut follower)).await;
            assert!(end.is_err());
            follower.cancel().await.unwrap();
            assert_eq!(outcome(&finish(&mut follower).await), Outcome::Cancelled);
        }
        server.stop().await;
    }

    #[tokio::test]
    async fn other_version_of_the_daemon() {
        let dir = tempfile::tempdir().unwrap();
        let mut listener = Listener::bind(dir.path()).unwrap();
        let daemon = async {
            let mut stream = BufReader::new(listener.accept().await.unwrap());
            stream.read_line(&mut String::new()).await.unwrap();
            let answer = serde_json::json!({
                "jsonrpc": "2.0", "id": 1, "result": {"protocol": PROTOCOL + 1, "server": "old/1.0"}
            })
            .to_string();
            stream.write_all(answer.as_bytes()).await.unwrap();
            stream.write_all(b"\n").await.unwrap();
            stream
        };
        let (_stream, client) = tokio::join!(daemon, Client::connect(dir.path(), "test/1.0"));
        let error = client.unwrap().unwrap().runs().await.unwrap_err();
        assert!(matches!(&error, ClientError::OtherVersion(server) if server == "old/1.0"));
    }
}
