//! The messages between clients and the daemon, which are JSON-RPC 2.0 with one message per line.

use maa_executor::DeviceSpec;
use serde::{Deserialize, Serialize};
use serde_json::{Value, value::RawValue};

use crate::{Error, RunId, RunMessage};

/// The version of the protocol. It increases with every incompatible change.
pub const PROTOCOL: u32 = 1;

/// The maximum length of a message in bytes, including the line break.
pub(crate) const MAX_LENGTH: u64 = 32 * 1024 * 1024;

#[derive(Deserialize)]
pub(crate) struct Request<'a> {
    pub id: Value,
    pub method: String,
    #[serde(borrow)]
    pub params: Option<&'a RawValue>,
}

impl Request<'_> {
    /// Parses the parameters of the method.
    pub fn params<T: for<'de> Deserialize<'de>>(&self) -> Result<T, RpcError> {
        let params = self.params.map_or("{}", RawValue::get);
        serde_json::from_str(params).map_err(|error| RpcError::new(INVALID_PARAMS, &error))
    }
}

/// Encodes a request.
pub(crate) fn request(id: u64, method: &str, params: &impl Serialize) -> String {
    #[derive(Serialize)]
    struct Request<'a, T> {
        jsonrpc: &'a str,
        id: u64,
        method: &'a str,
        params: T,
    }

    line(&Request {
        jsonrpc: "2.0",
        id,
        method,
        params,
    })
}

/// A message from the daemon: either the answer to the request with this ID, or a notification.
#[derive(Deserialize)]
pub(crate) struct Answer {
    pub id: Option<u64>,
    pub result: Option<Box<RawValue>>,
    pub error: Option<AnswerError>,
    pub method: Option<String>,
    pub params: Option<Box<RawValue>>,
}

#[derive(Deserialize)]
pub(crate) struct AnswerError {
    pub data: Option<String>,
    pub message: String,
}

/// The parameters of `hello`.
#[derive(Serialize, Deserialize)]
pub(crate) struct Hello {
    pub protocol: u32,
    pub client: String,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct HelloResult {
    pub protocol: u32,
    pub server: String,
}

/// The parameters of all methods for an existing run.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Run {
    pub id: RunId,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Screenshot {
    pub device: DeviceSpec,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct ScreenshotResult {
    pub png: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Click {
    pub device: DeviceSpec,
    pub x: i32,
    pub y: i32,
}

/// The parameters or the result of a method that has none.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Empty {}

/// The parameters of `run.message`.
#[derive(Serialize)]
pub(crate) struct Message<'a> {
    pub id: RunId,
    #[serde(flatten)]
    pub message: &'a RunMessage,
}

/// The parameters of `run.lagged`.
#[derive(Serialize, Deserialize)]
pub(crate) struct Lagged {
    pub id: RunId,
    pub count: u64,
}

pub(crate) const PARSE_ERROR: i32 = -32700;
pub(crate) const INVALID_REQUEST: i32 = -32600;
pub(crate) const METHOD_NOT_FOUND: i32 = -32601;
pub(crate) const INVALID_PARAMS: i32 = -32602;
/// The code of all errors that are defined by the daemon and told apart by [`RpcError::data`].
const DAEMON_ERROR: i32 = -32000;

#[derive(Debug, Serialize)]
pub(crate) struct RpcError {
    code: i32,
    message: String,
    /// The name of an error that is defined by the daemon.
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<&'static str>,
}

impl RpcError {
    pub fn new(code: i32, message: &impl ToString) -> Self {
        Self {
            code,
            message: message.to_string(),
            data: None,
        }
    }

    pub fn protocol_mismatch() -> Self {
        Self {
            code: DAEMON_ERROR,
            message: format!("this method requires version {PROTOCOL} of the protocol"),
            data: Some("protocol_mismatch"),
        }
    }
}

impl From<Error> for RpcError {
    fn from(error: Error) -> Self {
        Self {
            code: DAEMON_ERROR,
            message: error.to_string(),
            data: Some(match error {
                Error::InvalidSpec(_) => "invalid_spec",
                Error::VersionRemoved => "version_removed",
                Error::Busy => "busy",
                Error::Device(_) => "device_failed",
                Error::NotFound(_) => "not_found",
                Error::RestartRefused(_) => "restart_refused",
                Error::Restarting => "restarting",
                Error::ShuttingDown => "shutting_down",
            }),
        }
    }
}

/// Encodes the answer to a request.
pub(crate) fn response<T: Serialize>(id: &Value, result: Result<T, RpcError>) -> String {
    #[derive(Serialize)]
    struct Response<'a, T> {
        jsonrpc: &'a str,
        id: &'a Value,
        #[serde(flatten)]
        answer: Answer<T>,
    }
    #[derive(Serialize)]
    #[serde(rename_all = "lowercase")]
    enum Answer<T> {
        Result(T),
        Error(RpcError),
    }

    line(&Response {
        jsonrpc: "2.0",
        id,
        answer: result.map_or_else(Answer::Error, Answer::Result),
    })
}

/// Encodes a notification about a run.
pub(crate) fn notification(id: RunId, notification: &crate::Notification) -> String {
    #[derive(Serialize)]
    struct Notification<'a, T> {
        jsonrpc: &'a str,
        method: &'a str,
        params: T,
    }
    fn encode(method: &str, params: impl Serialize) -> String {
        line(&Notification {
            jsonrpc: "2.0",
            method,
            params,
        })
    }

    match notification {
        crate::Notification::Updated(info) => encode("run.updated", info),
        crate::Notification::Message(message) => encode("run.message", Message { id, message }),
        &crate::Notification::Lagged(count) => encode("run.lagged", Lagged { id, count }),
    }
}

fn line(message: &impl Serialize) -> String {
    // This cannot fail, because the keys of all maps are strings.
    let mut line = serde_json::to_string(message).unwrap_or_default();
    line.push('\n');
    line
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::Submission;

    /// Clients in other languages rely on these names.
    #[test]
    fn protocol_one_submission() {
        let submission = json!({
            "name": "run daily",
            "device": {
                "core": {
                    "library": "/lib/libMaaCore.so",
                    "ocr": {"gpu": "0"},
                    "resources": ["/share/maa"],
                    "locks": [],
                },
                "connection": {
                    "adb_path": "/bin/adb",
                    "address": "",
                    "config": "Waydroid",
                    "client_type": "Official",
                    "touch_mode": "maatouch",
                    "adb_lite": false,
                },
                "environment": "Waydroid",
            },
            "plan": {
                "sessions": [{
                    "name": null,
                    "login": {"account": null},
                    "tasks": [{"name": null, "type": "Fight", "params": {"stage": "1-7"}}],
                }],
                "close_game": true,
                "environment": {"start": true, "stop": "if_started"},
                "behavior": {"auto_reconnect": "once", "deployment_with_pause": false},
            },
            "when_busy": "queue",
            "detached": false,
        });
        let parsed: Submission = serde_json::from_value(submission.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), submission);
        for path in [
            "",
            "/device",
            "/device/core",
            "/device/connection",
            "/plan",
            "/plan/environment",
            "/plan/behavior",
            "/plan/sessions/0",
            "/plan/sessions/0/login",
            "/plan/sessions/0/tasks/0",
        ] {
            let mut unknown = submission.clone();
            unknown.pointer_mut(path).unwrap()["unknown"] = json!(true);
            assert!(
                serde_json::from_value::<Submission>(unknown).is_err(),
                "{path}"
            );
        }
    }

    #[test]
    fn protocol_one_run_info() {
        let info = json!({
            "id": 1, "name": "run daily", "device": "waydroid", "finished": true,
            "client": "maa-cli/0.8.0", "submitted_at": "2026-12-21T10:00:59Z", "waiting": null,
            "status": {
                "phase": {"finished": "succeeded"}, "errors": [],
                "sessions": [{"name": null, "tasks": [{
                    "name": "battle", "type": "Fight", "state": "succeeded", "error": null,
                    "started_at": "2026-12-21T10:01:00Z", "ended_at": "2026-12-21T10:03:00Z",
                    "detail": {"Fight": {
                        "stage": "1-7", "times": 1, "series": 1, "medicine": 0,
                        "expiring_medicine": 0, "stone": 0, "drops": [[]], "total_drops": []
                    }}
                }]}]
            }
        });
        let run: crate::RunInfo = serde_json::from_value(info.clone()).unwrap();
        let updated = crate::Notification::Updated(run.into());
        let message: Value = serde_json::from_str(&notification(1, &updated)).unwrap();
        assert_eq!(
            message,
            json!({"jsonrpc":"2.0", "method":"run.updated", "params":info})
        );
    }

    #[test]
    fn missing_messages() {
        let line = notification(3, &crate::Notification::Lagged(5));
        let message: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(message["method"], "run.lagged");
        assert_eq!(message["params"], json!({"id": 3, "count": 5}));
    }
}
