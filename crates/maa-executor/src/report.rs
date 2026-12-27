use std::{convert::Infallible, time::Duration};

use maa_worker::ReportRequest;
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

impl Reporter {
    pub fn new(agent: reqwest::Client) -> Self {
        let (pending, all_done) = mpsc::channel(1);
        Self {
            agent,
            pending,
            all_done,
        }
    }

    /// Hands private requests from the worker directly to the HTTP client.
    pub fn handler(&self) -> impl Fn(ReportRequest) + use<> {
        let agent = self.agent.clone();
        let pending = self.pending.clone();
        move |request| {
            let agent = agent.clone();
            let pending = pending.clone();
            tokio::spawn(async move {
                send(request, &agent).await;
                drop(pending);
            });
        }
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

async fn send(request: ReportRequest, agent: &reqwest::Client) {
    let ReportRequest {
        subtask,
        url,
        headers,
        body,
    } = request;

    let mut request = agent
        .post(url)
        .timeout(REQUEST_TIMEOUT)
        .header("Content-Type", "application/json");
    for (name, value) in headers {
        request = request.header(name, value);
    }
    match request.body(body).send().await {
        Ok(response) if response.status().is_success() => {
            log::info!("Sent report to {subtask:?}");
        }
        Ok(response) => log::warn!(
            "Failed to report to {subtask:?}: HTTP {}",
            response.status()
        ),
        Err(error) => log::warn!("Failed to report to {subtask:?}: {}", error.without_url()),
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{cell::RefCell, net::TcpListener, sync::Once, time::Instant};

    use maa_worker::ReportTarget;
    use tiny_http::{Request, Response, Server};

    use super::*;

    const LONG: Duration = Duration::from_secs(20);
    const SHORT: Duration = Duration::from_millis(100);
    const USER_ID: &str = "123456789";

    thread_local! {
        static LOGS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    /// Each test and its HTTP client run on the same thread.
    struct Logger;

    impl log::Log for Logger {
        fn enabled(&self, _: &log::Metadata) -> bool {
            true
        }

        fn log(&self, record: &log::Record) {
            LOGS.with_borrow_mut(|logs| logs.push(record.args().to_string()));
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
        LOGS.with_borrow(|logs| {
            assert!(logs.iter().all(|line| !line.contains(USER_ID)), "{logs:?}");
            logs.iter()
                .filter(|line| line.contains(text))
                .cloned()
                .collect()
        })
    }

    fn server() -> (Server, String) {
        let server = Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/report", server.server_addr());
        (server, url)
    }

    fn request(url: &str) -> ReportRequest {
        ReportRequest {
            subtask: ReportTarget::PenguinStats,
            url: url.to_owned(),
            headers: [
                ("authorization".into(), format!("PenguinID {USER_ID}")),
                ("User-Agent".into(), "MaaAssistantArknights/6.23.5".into()),
                ("X-Penguin-Idempotency-Key".into(), "MAA1".into()),
            ]
            .into(),
            body: format!(r#"{{ "uuid":"{USER_ID}" }}"#),
        }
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
        reporter.handler()(request(&url));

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
        assert_eq!(logs_containing("Sent report to PenguinStats").len(), 1);
    }

    #[tokio::test]
    async fn wait_for_slow_reports() {
        let (server, url) = server();
        let reporter = reporter();
        reporter.handler()(request(&url));
        // Not blocked by the first one, which is not answered yet
        reporter.handler()(request(&url));
        let requests = [receive(&server).await, receive(&server).await];

        let finish = tokio::spawn(reporter.finish(LONG));
        tokio::time::sleep(SHORT).await;
        assert!(!finish.is_finished());
        for request in requests {
            respond(request, 200);
        }
        finish.await.unwrap();
        assert_eq!(logs_containing("Sent report to PenguinStats").len(), 2);
    }

    #[tokio::test]
    async fn give_up_after_timeout() {
        let (server, url) = server();
        let reporter = reporter();
        reporter.handler()(request(&url));
        let received = receive(&server).await;

        let start = Instant::now();
        reporter.finish(SHORT).await;
        assert!(start.elapsed() < LONG);
        assert_eq!(logs_containing("still not sent after").len(), 1);

        // As long as the runtime lives, the report can still succeed.
        respond(received, 200);
        while logs_containing("Sent report to PenguinStats").is_empty() {
            assert!(start.elapsed() < LONG);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    #[tokio::test]
    async fn log_failures() {
        let reporter = reporter();
        let (server, url) = server();
        reporter.handler()(request(&url));
        respond(receive(&server).await, 500);
        let unused = TcpListener::bind("127.0.0.1:0").unwrap().local_addr();
        let url = format!("http://{}/report", unused.unwrap());
        reporter.handler()(ReportRequest {
            subtask: ReportTarget::Yituliu,
            ..request(&url)
        });
        reporter.finish(LONG).await;

        assert_eq!(logs_containing("Failed to report to PenguinStats"), [
            "Failed to report to PenguinStats: HTTP 500 Internal Server Error"
        ]);
        let failures = logs_containing("Failed to report to Yituliu");
        assert_eq!(failures.len(), 1);
        assert!(!failures[0].contains(&url), "{failures:?}");
    }
}
