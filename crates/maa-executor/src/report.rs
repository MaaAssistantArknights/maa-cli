use std::{collections::BTreeMap, convert::Infallible, time::Duration};

use maa_worker::CoreMessage;
use serde::Deserialize;
use tokio::{
    sync::mpsc::{self, Receiver, Sender},
    time::timeout,
};

/// The time limit of a request. Without it, a connection that is lost silently would keep its
/// task alive forever.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

/// A sender of reports to the statistics sites, Penguin Statistics and Yituliu.
///
/// MaaCore prepares the reports, but leaves it to its user to send them. Each one is sent once. A
/// failure is only logged, without the headers and the body, which contain the user IDs.
pub(crate) struct Reporter {
    agent: reqwest::Client,
    /// The channel that closes once all reports are done. Every pending report holds a clone of
    /// it.
    pending: Sender<Infallible>,
    all_done: Receiver<Infallible>,
}

#[derive(Deserialize)]
struct ReportRequest {
    subtask: String,
    url: String,
    headers: BTreeMap<String, String>,
    body: String,
}

impl Reporter {
    pub fn new(agent: reqwest::Client) -> Self {
        let (pending, all_done) = mpsc::channel(1);
        Self {
            agent,
            pending,
            all_done,
        }
    }

    /// Sends the report described by a `ReportRequest` in the background.
    pub fn report(&self, message: &CoreMessage) {
        let Ok(request) = serde_json::from_str::<ReportRequest>(message.details.get()) else {
            // The error may quote the user ID.
            log::warn!("MaaCore requested a report in an unknown format");
            return;
        };
        let agent = self.agent.clone();
        let pending = self.pending.clone();
        tokio::spawn(async move {
            request.send(&agent).await;
            drop(pending);
        });
    }

    /// Waits until all reports are sent or have failed, but not longer than `limit`.
    ///
    /// Reports that are still pending afterwards are lost if the process exits.
    pub async fn finish(mut self, limit: Duration) {
        drop(self.pending);
        if timeout(limit, self.all_done.recv()).await.is_err() {
            log::warn!("Some reports are still not sent after {limit:?}");
        }
    }
}

impl ReportRequest {
    async fn send(self, agent: &reqwest::Client) {
        let Self {
            subtask,
            url,
            headers,
            body,
        } = self;
        let service = match subtask.as_str() {
            "ReportToPenguinStats" => "Penguin Statistics",
            "ReportToYituliu" => "Yituliu",
            other => other,
        };
        log::debug!("Reporting to {service}: {url}");

        let mut request = agent
            .post(url)
            .timeout(REQUEST_TIMEOUT)
            .header("Content-Type", "application/json");
        for (name, value) in headers {
            request = request.header(name, value);
        }
        match request.body(body).send().await {
            Ok(response) if response.status().is_success() => {
                log::info!("Reported to {service}");
            }
            Ok(response) => log::warn!("Failed to report to {service}: HTTP {}", response.status()),
            Err(error) => {
                let error = error.without_url();
                let mut cause: &dyn std::error::Error = &error;
                while let Some(source) = cause.source() {
                    cause = source;
                }
                log::warn!("Failed to report to {service}: {cause}");
            }
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{
        net::TcpListener,
        sync::{Mutex, Once},
        time::Instant,
    };

    use maa_types::MessageKind;
    use serde_json::{Value, json, value::to_raw_value};
    use tiny_http::{Request, Response, Server};

    use super::*;

    const LONG: Duration = Duration::from_secs(20);
    const SHORT: Duration = Duration::from_millis(100);
    const USER_ID: &str = "123456789";

    static LOGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

    /// Records the logs of all tests, including those of the HTTP client.
    struct Logger;

    impl log::Log for Logger {
        fn enabled(&self, _: &log::Metadata) -> bool {
            true
        }

        fn log(&self, record: &log::Record) {
            LOGS.lock().unwrap().push(record.args().to_string());
        }

        fn flush(&self) {}
    }

    fn reporter() -> Reporter {
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            log::set_logger(&Logger).unwrap();
            log::set_max_level(log::LevelFilter::Debug);
        });
        Reporter::new(reqwest::Client::new())
    }

    fn logs_containing(text: &str) -> Vec<String> {
        let logs = LOGS.lock().unwrap();
        assert!(logs.iter().all(|line| !line.contains(USER_ID)), "{logs:?}");
        logs.iter()
            .filter(|line| line.contains(text))
            .cloned()
            .collect()
    }

    fn server() -> (Server, String) {
        let server = Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/report", server.server_addr());
        (server, url)
    }

    fn message(details: &Value) -> CoreMessage {
        CoreMessage {
            kind: MessageKind::ReportRequest,
            details: to_raw_value(details).unwrap(),
        }
    }

    /// The subtask identifies the logs of a test.
    fn request(subtask: &str, url: &str) -> CoreMessage {
        message(&json!({
            "subtask": subtask,
            "url": url,
            "headers": {
                "authorization": format!("PenguinID {USER_ID}"),
                "User-Agent": "MaaAssistantArknights/6.23.5",
                "X-Penguin-Idempotency-Key": "MAA1",
            },
            "body": format!(r#"{{ "uuid":"{USER_ID}" }}"#),
        }))
    }

    async fn receive(server: &Server) -> Request {
        let start = Instant::now();
        loop {
            if let Some(request) = server.try_recv().unwrap() {
                return request;
            }
            assert!(start.elapsed() < LONG);
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }

    fn respond(request: Request, status: u16) {
        let response = Response::from_string("").with_status_code(status);
        request.respond(response).unwrap();
    }

    #[tokio::test]
    async fn send_unchanged() {
        let (server, url) = server();
        let reporter = reporter();
        reporter.report(&request("ReportUnchanged", &url));

        let mut received = receive(&server).await;
        assert_eq!(received.method(), &tiny_http::Method::Post);
        assert_eq!(received.url(), "/report");
        for (name, value) in [
            ("Content-Type", "application/json"),
            ("Authorization", "PenguinID 123456789"),
            ("User-Agent", "MaaAssistantArknights/6.23.5"),
            ("X-Penguin-Idempotency-Key", "MAA1"),
        ] {
            let values: Vec<_> = received
                .headers()
                .iter()
                .filter(|header| header.field.as_str().as_str().eq_ignore_ascii_case(name))
                .map(|header| header.value.as_str())
                .collect();
            assert_eq!(values, [value], "{name}");
        }
        let mut body = String::new();
        received.as_reader().read_to_string(&mut body).unwrap();
        assert_eq!(body, r#"{ "uuid":"123456789" }"#);

        respond(received, 200);
        reporter.finish(LONG).await;
        assert_eq!(logs_containing("ReportUnchanged").len(), 2);
        assert_eq!(logs_containing("Reported to ReportUnchanged").len(), 1);
    }

    #[tokio::test]
    async fn wait_for_slow_reports() {
        let (server, url) = server();
        let reporter = reporter();
        reporter.report(&request("ReportSlowly", &url));
        // Not blocked by the first one, which is not answered yet
        reporter.report(&request("ReportSlowly", &url));
        let requests = [receive(&server).await, receive(&server).await];

        let finish = tokio::spawn(reporter.finish(LONG));
        tokio::time::sleep(SHORT).await;
        assert!(!finish.is_finished());
        for request in requests {
            respond(request, 200);
        }
        finish.await.unwrap();
        assert_eq!(logs_containing("Reported to ReportSlowly").len(), 2);
    }

    #[tokio::test]
    async fn give_up_after_timeout() {
        let (server, url) = server();
        let reporter = reporter();
        reporter.report(&request("ReportTooLate", &url));
        let received = receive(&server).await;

        let start = Instant::now();
        reporter.finish(SHORT).await;
        assert!(start.elapsed() < LONG);
        assert_eq!(logs_containing("still not sent after").len(), 1);

        // As long as the runtime lives, the report can still succeed.
        respond(received, 200);
        while logs_containing("Reported to ReportTooLate").is_empty() {
            assert!(start.elapsed() < LONG);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    #[tokio::test]
    async fn log_failures() {
        let reporter = reporter();
        let (server, url) = server();
        reporter.report(&request("ReportRejected", &url));
        respond(receive(&server).await, 500);
        let unused = TcpListener::bind("127.0.0.1:0").unwrap().local_addr();
        let url = format!("http://{}/report", unused.unwrap());
        reporter.report(&request("ReportToNobody", &url));
        reporter.finish(LONG).await;

        assert_eq!(logs_containing("Failed to report to ReportRejected"), [
            "Failed to report to ReportRejected: HTTP 500 Internal Server Error"
        ]);
        let failures = logs_containing("Failed to report to ReportToNobody");
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains("os error"), "{failures:?}");
    }

    #[tokio::test]
    async fn ignore_malformed_request() {
        let reporter = reporter();
        reporter.report(&message(
            &json!({ "subtask": "ReportMalformed", "headers": USER_ID }),
        ));
        reporter.finish(LONG).await;
        assert_eq!(logs_containing("unknown format").len(), 1);
    }
}
