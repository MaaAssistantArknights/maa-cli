#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Decode a MaaCore message ID and its JSON payload without linking MaaCore.
//!
//! These types follow MaaCore's [callback protocol](https://docs.maa.plus/en-us/protocol/callback-schema.html).
//! They can contain account names, device identifiers and private report requests.
//! Choose what to expose before logging or forwarding a callback.
//!
//! ```
//! use maa_callback::{Callback, ExtraInfo, Message, MessageKind};
//!
//! let text = r#"{"taskid":7,"what":"UseMedicine","details":{"count":2,"is_expiring":false}}"#;
//! let callback = Callback::decode(MessageKind::SubTaskExtraInfo, text)?;
//! assert_eq!(callback.task_id, 7);
//! assert!(matches!(
//!     callback.message,
//!     Message::SubTaskExtraInfo(ExtraInfo::UseMedicine {
//!         count: 2,
//!         is_expiring: false
//!     })
//! ));
//! # Ok::<(), serde_json::Error>(())
//! ```

mod connection;
mod extra;
mod report;
mod subtask;

pub use connection::{AsyncCallInfo, AsyncResult, ConnectionInfo, Resolution};
pub use extra::{DropItem, Experience, ExtraInfo, SettlementReason, Stage};
pub use maa_types::{
    Facility, MessageKind, OperBox, Operator, OwnedOperator, Room,
    primitive::{AsstMsgId, AsstTaskId},
};
pub use report::{ReportRequest, ReportTarget};
use serde::{Deserialize, Deserializer, de::IgnoredAny};
pub use subtask::{Failure, Step, StepName, SubTask, SubTaskError, SubTaskStart};

/// A callback directly from MaaCore, before task attribution or conversion to events.
pub struct Callback {
    /// Zero when the callback has no task ID.
    pub task_id: AsstTaskId,
    /// The task chain reported by MaaCore, which some subtasks omit.
    pub task_chain: Option<String>,
    /// The device identifier, when present.
    pub uuid: Option<String>,
    /// The diagnostic at the top level of the callback.
    pub why: Option<String>,
    /// The payload selected by the message ID.
    pub message: Message,
}

/// The message families correspond to MaaCore's `AsstMsg` IDs.
pub enum Message {
    InternalError,
    InitFailed,
    ConnectionInfo(ConnectionInfo),
    AllTasksCompleted,
    AsyncCallInfo(AsyncCallInfo),
    Destroyed,
    TaskChainError,
    TaskChainStart,
    TaskChainCompleted,
    TaskChainExtraInfo,
    TaskChainStopped,
    SubTaskError(SubTaskError),
    SubTaskStart(SubTaskStart),
    SubTaskCompleted,
    SubTaskExtraInfo(ExtraInfo),
    SubTaskStopped,
    ReportRequest(ReportRequest),
    /// An ID absent from the known message families.
    Unknown(AsstMsgId),
    /// A known family whose payload could not be decoded.
    Malformed(MessageKind),
}

impl Callback {
    /// Decodes the message kind and JSON string passed to the MaaCore callback.
    ///
    /// Unknown tags within a family map to its `Unknown` variant. Invalid payloads retain
    /// the task ID so a client can discard late messages before reporting an error.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid JSON or an invalid callback header, including a non-integer
    /// task ID. The error can contain private data from the input.
    pub fn decode(kind: MessageKind, text: &str) -> serde_json::Result<Self> {
        let marker = match kind {
            MessageKind::ConnectionInfo => return read(kind, text, Message::ConnectionInfo),
            MessageKind::AsyncCallInfo => return read(kind, text, Message::AsyncCallInfo),
            MessageKind::SubTaskError => return read(kind, text, Message::SubTaskError),
            MessageKind::SubTaskStart => return read(kind, text, Message::SubTaskStart),
            MessageKind::SubTaskExtraInfo => return read(kind, text, Message::SubTaskExtraInfo),
            MessageKind::ReportRequest => return read(kind, text, Message::ReportRequest),
            MessageKind::InternalError => Message::InternalError,
            MessageKind::InitFailed => Message::InitFailed,
            MessageKind::AllTasksCompleted => Message::AllTasksCompleted,
            MessageKind::Destroyed => Message::Destroyed,
            MessageKind::TaskChainError => Message::TaskChainError,
            MessageKind::TaskChainStart => Message::TaskChainStart,
            MessageKind::TaskChainCompleted => Message::TaskChainCompleted,
            MessageKind::TaskChainExtraInfo => Message::TaskChainExtraInfo,
            MessageKind::TaskChainStopped => Message::TaskChainStopped,
            MessageKind::SubTaskCompleted => Message::SubTaskCompleted,
            MessageKind::SubTaskStopped => Message::SubTaskStopped,
            MessageKind::Unknown(id) => Message::Unknown(id),
        };
        read(kind, text, |_: IgnoredAny| marker)
    }
}

#[derive(Deserialize)]
struct Envelope<T> {
    #[serde(default)]
    taskid: AsstTaskId,
    taskchain: Option<String>,
    uuid: Option<String>,
    why: Option<String>,
    // Keep the task ID even when the payload is malformed.
    #[serde(flatten)]
    body: Option<T>,
}

fn read<'de, T: Deserialize<'de>>(
    kind: MessageKind,
    text: &'de str,
    wrap: impl FnOnce(T) -> Message,
) -> serde_json::Result<Callback> {
    let data: Envelope<T> = serde_json::from_str(text)?;
    Ok(Callback {
        task_id: data.taskid,
        task_chain: data.taskchain,
        uuid: data.uuid,
        why: data.why,
        message: data.body.map_or(Message::Malformed(kind), wrap),
    })
}

// MaaCore can send an arbitrary details object even for a marker without fields.
fn ignore<'de, D: Deserializer<'de>>(d: D) -> Result<(), D::Error> {
    IgnoredAny::deserialize(d).map(drop)
}
