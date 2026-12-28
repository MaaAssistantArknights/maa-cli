use serde::{Deserialize, Serialize};

use crate::ignore;

/// Connection state, controller failures and screenshot diagnostics.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    ResolutionChanged(Option<Resolution>),
    MuMuExtrasInputStatus {
        available: bool,
        deferred: bool,
    },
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
        fault_times: Option<i64>,
    },
    #[serde(deserialize_with = "ignore")]
    TouchModeNotAvailable,
    #[serde(deserialize_with = "ignore")]
    UnsupportedPlayTools,
    #[serde(other, deserialize_with = "ignore")]
    Unknown,
}

/// Dimensions reported with an unsupported resolution, when available.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolution {
    pub width: Option<i64>,
    pub height: Option<i64>,
}

/// Completion of an asynchronous call to MaaCore.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsyncCallInfo {
    pub async_call_id: Option<maa_types::primitive::AsstAsyncCallId>,
    pub what: Option<String>,
    pub details: AsyncResult,
}

/// Result and elapsed time of an asynchronous call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsyncResult {
    pub ret: bool,
    pub cost: Option<i64>,
    pub error: Option<String>,
}

impl ConnectionInfo {
    /// Returns whether the device has to be connected again.
    pub fn lost(&self) -> bool {
        matches!(self, Self::Disconnect | Self::ResolutionChanged(_))
    }

    /// Describes a controller failure, or returns `None` for a progress notification.
    pub fn failure(&self, why: Option<&str>) -> Option<String> {
        use std::fmt::Write;

        let name = match self {
            Self::ConnectFailed => "ConnectFailed",
            Self::UnsupportedResolution(_) => "UnsupportedResolution",
            Self::ResolutionError => "ResolutionError",
            Self::TouchModeNotAvailable => "TouchModeNotAvailable",
            Self::UnsupportedPlayTools => "UnsupportedPlayTools",
            _ => return None,
        };
        let mut text = name.to_owned();
        if let Some(why) = why.filter(|why| !why.is_empty()) {
            let _ = write!(text, ": {why}");
        }
        if let Self::UnsupportedResolution(Some(Resolution {
            width: Some(w),
            height: Some(h),
        })) = self
        {
            let _ = write!(text, " ({w} × {h})");
        }
        Some(text)
    }
}
