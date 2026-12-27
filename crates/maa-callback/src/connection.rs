use serde::Deserialize;

use crate::ignore;

/// Connection state, controller failures and screenshot diagnostics.
#[derive(Deserialize)]
#[serde(tag = "what", content = "details")]
pub enum ConnectionInfo {
    #[serde(deserialize_with = "ignore")]
    UuidGot,
    #[serde(deserialize_with = "ignore")]
    ConnectFailed,
    ResolutionGot {
        width: i64,
        height: i64,
    },
    UnsupportedResolution(Option<Resolution>),
    #[serde(deserialize_with = "ignore")]
    ResolutionError,
    #[serde(deserialize_with = "ignore")]
    Connected,
    #[serde(deserialize_with = "ignore")]
    Disconnect,
    #[serde(deserialize_with = "ignore")]
    ResolutionChanged,
    Reconnecting {
        times: i64,
    },
    #[serde(deserialize_with = "ignore")]
    Reconnected,
    #[serde(deserialize_with = "ignore")]
    ScreencapFailed,
    FastestWayToScreencap {
        method: String,
        cost: i64,
    },
    ScreencapCost {
        avg: i64,
        min: i64,
        max: i64,
    },
    #[serde(deserialize_with = "ignore")]
    TouchModeNotAvailable,
    #[serde(deserialize_with = "ignore")]
    UnsupportedPlayTools,
    #[serde(other, deserialize_with = "ignore")]
    Unknown,
}

/// Dimensions reported with an unsupported resolution, when available.
#[derive(Deserialize)]
pub struct Resolution {
    pub width: Option<i64>,
    pub height: Option<i64>,
}

/// Completion of an asynchronous call to MaaCore.
#[derive(Deserialize)]
pub struct AsyncCallInfo {
    pub async_call_id: Option<maa_types::primitive::AsstAsyncCallId>,
    pub what: Option<String>,
    pub details: AsyncResult,
}

/// Result and elapsed time of an asynchronous call.
#[derive(Deserialize)]
pub struct AsyncResult {
    pub ret: bool,
    pub cost: Option<i64>,
    pub error: Option<String>,
}
