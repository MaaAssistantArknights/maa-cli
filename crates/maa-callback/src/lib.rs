#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Decode MaaCore callbacks without loading MaaCore.
//!
//! An [`Event`] can be shared with observers. The other callbacks complete a call,
//! request a report or announce destruction of the instance.
//!
//! ```
//! use maa_callback::{Callback, EventKind, ExtraInfo, MessageKind};
//!
//! let text = r#"{"taskid":7,"what":"UseMedicine","details":{"count":2,"is_expiring":false,"medicines":[{"use":2,"inventory":4,"expire_days":-1}]}}"#;
//! let Callback::Event(event) = Callback::decode(MessageKind::SubTaskExtraInfo, text)? else {
//!     panic!("expected a task event");
//! };
//! assert_eq!(event.task_id, Some(7));
//! assert!(matches!(
//!     event.kind,
//!     EventKind::SubTaskExtraInfo(ExtraInfo::UseMedicine {
//!         count: 2,
//!         is_expiring: false,
//!         ..
//!     })
//! ));
//! # Ok::<(), serde_json::Error>(())
//! ```

mod connection;
mod extra;
mod report;
mod subtask;

pub use connection::{AsyncCallInfo, AsyncResult, ConnectionInfo, Resolution};
pub use extra::*;
pub use maa_types::{
    Facility, MessageKind, OperBox, Operator, OwnedOperator, Room, TaskType, primitive::AsstTaskId,
};
pub use report::{ReportRequest, ReportTarget};
use serde::{Deserialize, Deserializer, Serialize, de::IgnoredAny};
pub use subtask::{ErrorDetails, Failure, Step, StepName, SubTask, SubTaskError, SubTaskInfo};

/// A [MaaCore callback](https://docs.maa.plus/en-us/protocol/callback-schema.html).
pub enum Callback {
    /// A message that observers can consume.
    Event(Event),
    /// Completion of an asynchronous request to MaaCore.
    AsyncCallInfo(AsyncCallInfo),
    /// An HTTP request for the report handler only.
    ReportRequest {
        task_id: Option<AsstTaskId>,
        request: ReportRequest,
    },
    /// The instance has been destroyed.
    Destroyed,
}

/// A typed observation from MaaCore. A task ID is local to one instance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// Absent for callbacks with a zero or missing task ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<AsstTaskId>,
    /// The task chain name, if available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_chain: Option<String>,
    /// The device identifier reported by MaaCore.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    /// A reason provided at the top level of the callback.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// The payload selected by the message ID.
    #[serde(flatten)]
    pub kind: EventKind,
}

/// The observable message families in MaaCore's `AsstMsg`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum EventKind {
    InternalError,
    InitFailed {
        what: Option<String>,
    },
    ConnectionInfo(ConnectionInfo),
    AllTasksCompleted {
        finished_tasks: Vec<AsstTaskId>,
    },
    TaskChainError {
        error: Option<String>,
    },
    TaskChainStart,
    TaskChainCompleted,
    TaskChainExtraInfo(TaskChainInfo),
    TaskChainStopped,
    SubTaskError(SubTaskError),
    SubTaskStart(SubTaskInfo),
    SubTaskCompleted(SubTaskInfo),
    SubTaskExtraInfo(ExtraInfo),
    SubTaskStopped(SubTaskInfo),
    /// An unrecognized message ID or action.
    Unknown {
        kind: MessageKind,
        what: Option<String>,
    },
    /// Required data for a known callback is missing or invalid.
    Malformed(MessageKind),
}

/// A task chain may provide only the common [`Event`] fields.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskChainInfo {
    pub what: Option<TaskChainAction>,
    /// Cost of the rejected route. The reason is in [`Event::why`].
    pub node_cost: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskChainAction {
    RoutingRestart,
    #[serde(untagged)]
    Unknown(String),
}

impl Event {
    /// Creates an event without a task or device association.
    pub fn new(kind: EventKind) -> Self {
        Self {
            task_id: None,
            task_chain: None,
            uuid: None,
            why: None,
            kind,
        }
    }

    /// Returns a process step only when it starts. A completion does not count twice.
    pub fn process_step(&self) -> Option<&Step> {
        if let EventKind::SubTaskStart(SubTaskInfo {
            subtask: Some(SubTask::ProcessTask),
            details,
        }) = &self.kind
        {
            details.as_ref()
        } else {
            None
        }
    }

    /// Returns the task name of a process step as it starts.
    pub fn step_name(&self) -> Option<&StepName> {
        self.process_step()?.task.as_ref()
    }

    /// Returns whether a regular or annihilation battle has started.
    pub fn is_battle_start(&self) -> bool {
        matches!(
            self.step_name(),
            Some(StepName::StartButton2 | StepName::AnnihilationConfirm)
        )
    }

    /// Returns the offline prompt, including the one dismissed during login.
    pub fn offline_prompt(&self) -> Option<&StepName> {
        let EventKind::SubTaskStart(info) = &self.kind else {
            return None;
        };
        info.details.as_ref()?.task.as_ref().filter(|s| {
            matches!(
                s,
                StepName::OfflineConfirm | StepName::OfflineConfirmAfterBattle
            )
        })
    }

    /// Returns whether the game went offline outside the login task.
    pub fn is_game_offline(&self) -> bool {
        self.offline_prompt().is_some()
            && self
                .task_chain
                .as_deref()
                .and_then(|name| name.parse().ok())
                != Some(TaskType::StartUp)
    }
}

impl Callback {
    /// Decodes a message ID and JSON text. A malformed event retains its task ID
    /// so a consumer can drop late messages before applying them.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid JSON, an invalid header or an invalid internal
    /// request. Errors can contain text from the input.
    pub fn decode(kind: MessageKind, text: &str) -> serde_json::Result<Self> {
        use MessageKind as Id;
        let marker = match kind {
            Id::AsyncCallInfo => return serde_json::from_str(text).map(Self::AsyncCallInfo),
            Id::ReportRequest => {
                #[derive(Deserialize)]
                struct Report {
                    #[serde(default)]
                    taskid: AsstTaskId,
                    #[serde(flatten)]
                    request: ReportRequest,
                }
                let Report { taskid, request } = serde_json::from_str(text)?;
                return Ok(Self::ReportRequest {
                    task_id: (taskid != 0).then_some(taskid),
                    request,
                });
            }
            Id::Destroyed => return Ok(Self::Destroyed),
            Id::ConnectionInfo => return read(kind, text, EventKind::ConnectionInfo),
            Id::InitFailed => {
                #[derive(Deserialize)]
                struct Init {
                    what: Option<String>,
                }
                return read(kind, text, |Init { what }| EventKind::InitFailed { what });
            }
            Id::AllTasksCompleted => {
                #[derive(Deserialize)]
                struct Finished {
                    #[serde(default)]
                    finished_tasks: Vec<AsstTaskId>,
                }
                return read(kind, text, |Finished { finished_tasks }| {
                    EventKind::AllTasksCompleted { finished_tasks }
                });
            }
            Id::TaskChainError => {
                #[derive(Deserialize)]
                struct Error {
                    details: Option<Exception>,
                }
                #[derive(Deserialize)]
                struct Exception {
                    error: Option<String>,
                }
                return read(kind, text, |Error { details }| EventKind::TaskChainError {
                    error: details.and_then(|d| d.error),
                });
            }
            Id::TaskChainExtraInfo => return read(kind, text, EventKind::TaskChainExtraInfo),
            Id::SubTaskError => return read(kind, text, EventKind::SubTaskError),
            Id::SubTaskStart => return read(kind, text, EventKind::SubTaskStart),
            Id::SubTaskCompleted => return read(kind, text, EventKind::SubTaskCompleted),
            Id::SubTaskExtraInfo => return read(kind, text, EventKind::SubTaskExtraInfo),
            Id::SubTaskStopped => return read(kind, text, EventKind::SubTaskStopped),
            Id::InternalError => EventKind::InternalError,
            Id::TaskChainStart => EventKind::TaskChainStart,
            Id::TaskChainCompleted => EventKind::TaskChainCompleted,
            Id::TaskChainStopped => EventKind::TaskChainStopped,
            Id::Unknown(_) => EventKind::Unknown { kind, what: None },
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
    // Keep the header even if the payload is malformed.
    #[serde(flatten)]
    body: Option<T>,
}

fn read<'de, T: Deserialize<'de>>(
    kind: MessageKind,
    text: &'de str,
    wrap: impl FnOnce(T) -> EventKind,
) -> serde_json::Result<Callback> {
    let data: Envelope<T> = serde_json::from_str(text)?;
    let payload = data.body.map_or(EventKind::Malformed(kind), wrap);
    let payload = match payload {
        EventKind::ConnectionInfo(ConnectionInfo::Unknown)
        | EventKind::SubTaskExtraInfo(ExtraInfo::Unknown)
        | EventKind::Unknown { .. } => {
            // Serde's catch-all drops the tag. Recover just its name on unknown messages.
            #[derive(Deserialize)]
            struct Tag {
                what: Option<String>,
            }
            let what = serde_json::from_str::<Tag>(text)
                .ok()
                .and_then(|tag| tag.what);
            EventKind::Unknown { kind, what }
        }
        EventKind::TaskChainExtraInfo(TaskChainInfo {
            what: Some(TaskChainAction::Unknown(what)),
            ..
        }) => EventKind::Unknown {
            kind,
            what: Some(what),
        },
        EventKind::TaskChainExtraInfo(TaskChainInfo {
            what: Some(TaskChainAction::RoutingRestart),
            node_cost: None,
        }) => EventKind::Malformed(kind),
        EventKind::SubTaskStart(SubTaskInfo {
            subtask: Some(SubTask::ProcessTask),
            details: None | Some(Step { task: None, .. }),
        }) => EventKind::Malformed(kind),
        EventKind::SubTaskExtraInfo(ExtraInfo::RecruitResult { level, .. }) if level > 6 => {
            EventKind::Malformed(kind)
        }
        _ => payload,
    };
    Ok(Callback::Event(Event {
        task_id: (data.taskid != 0).then_some(data.taskid),
        task_chain: data.taskchain,
        uuid: data.uuid,
        why: data.why,
        kind: payload,
    }))
}

// MaaCore can send an arbitrary details object even for a marker without fields.
fn ignore<'de, D: Deserializer<'de>>(d: D) -> Result<(), D::Error> {
    IgnoredAny::deserialize(d).map(drop)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn event(kind: MessageKind, text: &str) -> Event {
        let Callback::Event(event) = Callback::decode(kind, text).unwrap() else {
            panic!("expected an event");
        };
        let encoded = serde_json::to_vec(&event).unwrap();
        assert_eq!(event, serde_json::from_slice(&encoded).unwrap());
        event
    }

    #[test]
    fn process_steps_keep_their_names_and_phase() {
        use MessageKind::{SubTaskCompleted, SubTaskStart, SubTaskStopped};

        let step = |name| {
            format!(r#"{{"taskid":7,"subtask":"ProcessTask","details":{{"task":"{name}"}}}}"#)
        };
        let start = |name| event(SubTaskStart, &step(name));
        assert!(start("StartButton2").is_battle_start());
        assert!(start("AnnihilationConfirm").is_battle_start());
        assert!(!start("UseMedicine").is_battle_start());
        let other = start("NewStep");
        assert_eq!(other.task_id, Some(7));
        assert_eq!(
            other.step_name(),
            Some(&StepName::Unknown("NewStep".into()))
        );

        let raw = step("StartButton2");
        let completed = event(SubTaskCompleted, &raw);
        let stopped = event(SubTaskStopped, &raw);
        assert!(matches!(completed.kind, EventKind::SubTaskCompleted(_)));
        assert!(matches!(stopped.kind, EventKind::SubTaskStopped(_)));
        assert!(completed.process_step().is_none());
        assert!(stopped.process_step().is_none());
        let missing = event(SubTaskStart, r#"{"subtask":"ProcessTask","details":{}}"#);
        assert_eq!(missing.kind, EventKind::Malformed(SubTaskStart));
    }

    #[test]
    fn extra_info_survives_transport() {
        use EventKind::SubTaskExtraInfo as Extra;
        use ExtraInfo::*;

        let info = |raw| event(MessageKind::SubTaskExtraInfo, raw).kind;
        for raw in [
            r#"{"what":"ProductChanged","details":{"facility":"Mfg","index":0,"product":"PureGold"}}"#,
            r#"{"what":"StageDrops","details":{"stage":{"stageCode":"1-7","stageId":"main_01-07"},"stars":3,"cur_times":2,"drops":[{"itemId":"30012","itemName":"Orirock Cube","quantity":2,"dropType":"NORMAL_DROP"}],"stats":[{"itemId":"30012","itemName":"Orirock Cube","quantity":5,"addQuantity":2}]}}"#,
            r#"{"what":"RecruitResult","details":{"level":3,"tags":["Guard"],"result":[{"tags":["Guard"],"level":3,"opers":[{"id":"char_283_midn","name":"Midnight","level":3}]}]}}"#,
            r#"{"what":"OperProgressDetail","details":{"role":"Warrior","name":"Midnight","result":"Success","result_detail":"Completed","skill_level":7}}"#,
            r#"{"what":"BlackFlowStartRun","details":{"status":"reward_picked","rewards":["A"]}}"#,
            r#"{"what":"MaterialSynthesisIngredient","details":{"material":"Orirock Cube","material_id":"30012","depth":1,"ingredient":2}}"#,
            r#"{"what":"StrongholdSettlement","details":{"cleared":true,"progress":3,"total":60,"attempted":4,"strategy":"A"}}"#,
            r#"{"what":"CopilotPrecheckFile","details":{"nav_name":"1-7","filename":"1-7.json"}}"#,
        ] {
            let Extra(decoded) = info(raw) else {
                panic!("{raw}")
            };
            assert_eq!(
                serde_json::to_value(decoded).unwrap(),
                serde_json::from_str::<serde_json::Value>(raw).unwrap()
            );
        }
        let depot = info(r#"{"what":"DepotInfo","details":{"done":true,"data":"{\"4001\":123}"}}"#);
        assert!(matches!(depot, Extra(DepotInfo(items)) if items.data["4001"] == 123));
        let roster = info(
            r#"{"what":"OperBoxInfo","details":{"done":false,"all_opers":[],"own_opers":[]}}"#,
        );
        assert!(matches!(roster, Extra(OperBoxInfo(_))));
        let ocr =
            info(r#"{"what":"RoguelikeSettlement","details":{"game_pass":true,"exp":" 100 "}}"#);
        assert!(matches!(
            ocr,
            Extra(RoguelikeSettlement(result)) if result.game_pass && result.exp == Some(100)
        ));
        let missing = info(r#"{"what":"UseMedicine","details":{"count":2}}"#);
        assert_eq!(missing, EventKind::Malformed(MessageKind::SubTaskExtraInfo));
    }

    #[test]
    fn unknown_and_malformed_extra_info() {
        let kind = MessageKind::SubTaskExtraInfo;
        let unknown = MessageKind::Unknown(9999);
        assert_eq!(
            event(unknown, r#"{"what":"NewAction"}"#).kind,
            EventKind::Unknown {
                kind: unknown,
                what: Some("NewAction".into()),
            }
        );
        for what in ["ProductUnknown", "RecruitRobotTag", "FutureEvent"] {
            let raw = format!(r#"{{"what":"{what}","details":{{}},"taskid":7}}"#);
            let decoded = event(kind, &raw);
            assert_eq!(decoded.task_id, Some(7));
            assert_eq!(decoded.kind, EventKind::Unknown {
                kind,
                what: Some(what.into())
            });
        }
        for raw in [
            r#"{"what":"StageDrops","details":{"stage":{"stageCode":"1-7"},"stars":3,"stats":[],"drops":[{"itemName":"LMD","quantity":1,"dropType":"NORMAL_DROP"}]}}"#,
            r#"{"what":"RoguelikeSettlement","details":{"game_pass":true,"exp":false}}"#,
            r#"{"what":"StageQueueMissionCompleted","details":{"stage_code":"1-7"}}"#,
            r#"{"what":"ProductChanged","details":{"product":"PureGold"}}"#,
            r#"{"what":"StrongholdStrategy","details":{"name":"A","passed":true,"target":3}}"#,
        ] {
            assert_eq!(event(kind, raw).kind, EventKind::Malformed(kind));
        }
    }

    #[test]
    fn fight_progress_can_omit_readings() {
        use EventKind::SubTaskExtraInfo as Extra;
        use ExtraInfo::{FightTimes, SanityBeforeStage};

        let info = |raw| event(MessageKind::SubTaskExtraInfo, raw).kind;
        let limit = info(r#"{"what":"FightTimes","details":{"times_finished":3,"finished":true}}"#);
        assert_eq!(
            limit,
            Extra(FightTimes {
                times_finished: Some(3),
                finished: Some(true),
                series: None,
                sanity_cost: None,
            })
        );
        let sanity = info(
            r#"{"what":"SanityBeforeStage","details":{"report_time":"2026-12-28 00:00:00.000"}}"#,
        );
        assert_eq!(
            sanity,
            Extra(SanityBeforeStage {
                report_time: "2026-12-28 00:00:00.000".into(),
                current_sanity: None,
                max_sanity: None,
            })
        );
        let empty = info(r#"{"what":"FightTimes","details":{}}"#);
        assert!(matches!(empty, Extra(FightTimes { series: None, .. })));
    }

    #[test]
    fn failure_details() {
        use ConnectionInfo::*;

        let screen = Resolution {
            width: Some(960),
            height: Some(540),
        };
        for (info, why, text) in [
            (
                UnsupportedResolution(Some(screen)),
                "Too small",
                "UnsupportedResolution: Too small (960 × 540)",
            ),
            (
                UnsupportedPlayTools,
                "NeedUpgrade",
                "UnsupportedPlayTools: NeedUpgrade",
            ),
            (TouchModeNotAvailable, "", "TouchModeNotAvailable"),
            (ConnectFailed, "Device busy", "ConnectFailed: Device busy"),
        ] {
            assert_eq!(info.failure(Some(why)).as_deref(), Some(text));
        }
    }

    #[test]
    fn task_chain_details() {
        use MessageKind::{TaskChainError, TaskChainExtraInfo};

        let error = event(TaskChainError, r#"{"details":{"error":"OutOfMemory"}}"#);
        assert_eq!(error.kind, EventKind::TaskChainError {
            error: Some("OutOfMemory".into())
        });
        let chain = |raw| event(TaskChainExtraInfo, raw);
        let plain = chain(r#"{"taskid":7,"taskchain":"Fight"}"#);
        assert!(matches!(
            plain.kind,
            EventKind::TaskChainExtraInfo(TaskChainInfo { what: None, .. })
        ));
        let missing = chain(r#"{"what":"RoutingRestart"}"#);
        assert_eq!(missing.kind, EventKind::Malformed(TaskChainExtraInfo));
        let route =
            chain(r#"{"what":"RoutingRestart","why":"TooManyBattlesAhead","node_cost":30}"#);
        assert_eq!(route.why.as_deref(), Some("TooManyBattlesAhead"));
        assert_eq!(
            route.kind,
            EventKind::TaskChainExtraInfo(TaskChainInfo {
                what: Some(TaskChainAction::RoutingRestart),
                node_cost: Some(30),
            })
        );
    }
}
