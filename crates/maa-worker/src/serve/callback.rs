//! Decode MaaCore's wire format here. Only public observations leave the worker.

use maa_run_types::{ConnectionEvent, ConnectionFailure, CoreEvent, Room, StageDrop, mask};
use maa_types::{MessageKind, TaskType};
use serde::{Deserialize, Deserializer, de::IgnoredAny};
use serde_json::Value;

// Declare the private Serde variants next to their conversion to public events.
// Unknown tags and malformed payloads must never carry the input or a Serde error.
macro_rules! decode {
    ($input:expr, $kind:ident, #[$tag:meta] {
        $(
            $(#[$attr:meta])* $variant:ident
            $({ $($(#[$field_attr:meta])* $field:ident: $ty:ty),+ $(,)? })?
            $(($arg:ident: $inner:ty))?
            => $event:expr,
        )+
    }) => {{
        #[derive(Deserialize)]
        #[$tag]
        enum Wire {
            $(
                $(#[$attr])* $variant
                $({ $($(#[$field_attr])* $field: $ty),+ })?
                $(($inner))?,
            )+
            #[serde(other, deserialize_with = "ignore")]
            Other,
        }
        match Wire::deserialize($input) {
            $(Ok(Wire::$variant $({ $($field),+ })? $(($arg))?) => $event,)+
            Ok(Wire::Other) => CoreEvent::Unknown(MessageKind::$kind),
            Err(_) => CoreEvent::Malformed(MessageKind::$kind),
        }
    }};
}

// For marker events MaaCore may omit details or include an arbitrary object.
fn ignore<'de, D: Deserializer<'de>>(deserializer: D) -> Result<(), D::Error> {
    IgnoredAny::deserialize(deserializer).map(drop)
}

pub(super) fn event(
    kind: MessageKind,
    content: &Value,
    running: Option<TaskType>,
) -> Option<CoreEvent> {
    use CoreEvent::*;

    let task = || {
        TaskType::deserialize(&content["taskchain"])
            .ok()
            .or(running)
    };
    let malformed = Malformed(kind);
    Some(match kind {
        MessageKind::InitFailed => InitializationFailed,
        MessageKind::ConnectionInfo => connection(content),
        MessageKind::TaskChainStart => task().map_or(malformed, TaskStarted),
        MessageKind::TaskChainCompleted => task().map_or(malformed, TaskCompleted),
        MessageKind::TaskChainStopped => task().map_or(malformed, TaskStopped),
        MessageKind::TaskChainError => task().map_or(malformed, TaskFailed),
        MessageKind::AllTasksCompleted => AllTasksCompleted,
        MessageKind::SubTaskError => failure(content),
        MessageKind::SubTaskStart => return step(content, task()),
        MessageKind::SubTaskExtraInfo => info(content).unwrap_or(malformed),
        MessageKind::Unknown(_) => Unknown(kind),
        MessageKind::InternalError
        | MessageKind::TaskChainExtraInfo
        | MessageKind::SubTaskCompleted
        | MessageKind::SubTaskStopped
        | MessageKind::AsyncCallInfo
        | MessageKind::Destroyed
        | MessageKind::ReportRequest => return None,
    })
}

#[derive(Deserialize)]
struct Resolution {
    width: i64,
    height: i64,
}

fn connection(content: &Value) -> CoreEvent {
    use ConnectionEvent::*;
    use ConnectionFailure::*;
    use CoreEvent::Connection;

    // Other controller diagnostics can contain commands or device identifiers.
    let reason = |known: &[&str]| {
        let why = content["why"].as_str()?;
        known.contains(&why).then(|| why.to_owned())
    };
    decode!(content, ConnectionInfo, #[serde(tag = "what", content = "details")] {
        #[serde(deserialize_with = "ignore")]
        UuidGot => Connection(UuidGot),
        #[serde(deserialize_with = "ignore")]
        ConnectFailed => Connection(Failed(ConnectFailed {
            reason: reason(CONNECT_FAILURE_REASONS),
        })),
        ResolutionGot { width: i64, height: i64 } => Connection(ResolutionGot { width, height }),
        #[serde(deserialize_with = "ignore")]
        UnsupportedResolution => Connection(Failed(UnsupportedResolution {
            reason: reason(&["Low screen resolution", "Not 16:9"]),
            size: Resolution::deserialize(&content["details"]).ok().map(|size| (size.width, size.height)),
        })),
        #[serde(deserialize_with = "ignore")]
        ResolutionError => Connection(Failed(ResolutionError {
            reason: reason(&["Display command failed to exec", "Get resolution failed"]),
        })),
        #[serde(deserialize_with = "ignore")]
        Connected => Connection(Connected),
        #[serde(deserialize_with = "ignore")]
        Disconnect => Connection(Disconnect),
        #[serde(deserialize_with = "ignore")]
        ResolutionChanged => Connection(ResolutionChanged),
        Reconnecting { times: i64 } => Connection(Reconnecting { times }),
        #[serde(deserialize_with = "ignore")]
        Reconnected => Connection(Reconnected),
        #[serde(deserialize_with = "ignore")]
        ScreencapFailed => Connection(ScreencapFailed),
        FastestWayToScreencap { method: String, cost: i64 } =>
            Connection(FastestWayToScreencap { method, cost }),
        ScreencapCost { avg: i64, min: i64, max: i64 } =>
            Connection(ScreencapCost { avg, min, max }),
        #[serde(deserialize_with = "ignore")]
        TouchModeNotAvailable => Connection(Failed(TouchModeNotAvailable)),
        #[serde(deserialize_with = "ignore")]
        UnsupportedPlayTools => Connection(Failed(UnsupportedPlayTools {
            reason: reason(&["NeedUpgrade"]),
        })),
    })
}

const CONNECT_FAILURE_REASONS: &[&str] = &[
    "ConfigNotFound",
    "Cannot connect: address appears to be serial number but device not found",
    "Connection command did not report \"connected\"",
    "Connection command failed to exec",
    "Uuid command failed to exec",
    "Uuid invalid or shell command not available",
    "Android version command failed to exec",
    "Android version invalid or shell command not available",
    "Display command failed to exec",
    "MaaAdbControlUnit failed to connect",
    "MaaFwAdbControlUnit failed to get UUID",
    "screen_resolution missing in config",
    "MaaAndroidNativeControlUnit creation failed",
    "MaaAndroidNativeControlUnit failed to connect",
    "MaaAndroidNativeControlUnit failed to get UUID",
    "connection extras for MaaFw is required but not set",
    "control_unit missing or invalid in connection extras",
    "Failed to load MaaFw control unit library",
    "Failed to create MaaFw control unit",
    "MaaFw control unit failed to connect",
    "MaaFw control unit failed to get UUID",
];

fn failure(content: &Value) -> CoreEvent {
    use CoreEvent::*;

    // Copilot can fail while appending a task, before a subtask exists.
    if content["what"] == "CopilotFileReadError" {
        return CopilotFileReadError;
    }
    decode!(content, SubTaskError, #[serde(tag = "subtask")] {
        StartGameTask => GameStartFailed,
        AutoRecruitTask { why: String } => RecruitFailed(why),
        RecognizeDrops => DropRecognitionFailed,
        ReportToPenguinStats => PenguinReportFailed,
        CheckStageValid => InvalidStage,
    })
}

fn step(content: &Value, task: Option<TaskType>) -> Option<CoreEvent> {
    use CoreEvent::*;

    let offline = |after_battle| GameOffline {
        during_login: task == Some(TaskType::StartUp),
        after_battle,
    };
    let event = decode!(&content["details"], SubTaskStart, #[serde(tag = "task")] {
        OfflineConfirm => offline(false),
        OfflineConfirmAfterBattle => offline(true),
        #[serde(alias = "AnnihilationConfirm")]
        StartButton2 => BattleStarted,
        // Only the confirmation in SubTaskExtraInfo accounts for medicine.
        UseMedicine => return None,
        StoneConfirm { exec_times: Option<u32> } => StoneUsed(exec_times),
        AbandonAction => AutoDeployFailed,
        RecruitRefreshConfirm => TagsRefreshed,
        RecruitConfirm => Recruited,
        InfrastDormDoubleConfirmButton => DormDoubleConfirmed,
        StartExplore { exec_times: Option<u32> } => ExplorationStarted(exec_times),
        ExitThenAbandon => ExplorationAbandoned,
        AbandonConfirm => AbandonConfirmed,
        ExitThenConfirm => ExplorationConfirmed,
        GamePass => ExplorationPassed,
        MissionFailedFlag2 => ExplorationFailed,
        MissionCompletedFlag => MissionCompleted,
        MissionFailedFlag => MissionFailed,
        StageTraderEnter => TraderEntered,
        StageSafeHouseEnter => SafeHouseEntered,
        #[serde(alias = "StageCombatDpsEnter")]
        StageCombatOpsEnter => CombatEntered,
        #[serde(alias = "StageEmergencyDps")]
        StageEmergencyOps => EmergencyEntered,
        #[serde(alias = "StageDreadfulFoe-5Enter")]
        StageDreadfulFoe => DreadfulFoe,
        StageTraderInvestSystemFull => InvestmentFull,
        StageTraderSpecialShoppingAfterRefresh => SpecialItemBought,
        BattleStartAll => MissionStarted,
    });
    (matches!(event, GameOffline { .. }) || content["subtask"] == "ProcessTask").then_some(event)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DropItem {
    item_id: Option<String>,
    item_name: String,
    quantity: u32,
}

#[derive(Deserialize)]
struct Stage {
    #[serde(rename = "stageCode")]
    code: Option<String>,
}

#[derive(Deserialize)]
struct SettlementReason {
    why: Option<String>,
}

fn info(content: &Value) -> Option<CoreEvent> {
    use CoreEvent::*;

    Some(
        decode!(content, SubTaskExtraInfo, #[serde(tag = "what", content = "details")] {
            AccountSwitch { account_name: String } => AccountSwitched(mask(&account_name)),
            FightTimes { series: u32 } => BattleSeries(series),
            StageDrops { stage: Option<Stage>, drops: Vec<DropItem> } => StageDrops {
                stage: stage.and_then(|s| s.code),
                drops: drops.into_iter().map(|item| StageDrop {
                    id: item.item_id,
                    name: item.item_name,
                    quantity: item.quantity,
                }).collect(),
            },
            SanityBeforeStage { current_sanity: i64, max_sanity: i64 } => Sanity {
                current: current_sanity,
                max: max_sanity,
            },
            UseMedicine { count: u32, is_expiring: bool } => MedicineUsed { count, expiring: is_expiring },
            EnterFacility(room: Room) => EnteredFacility(room),
            #[serde(deserialize_with = "ignore")]
            ProductIncorrect => ProductIncorrect,
            #[serde(deserialize_with = "ignore")]
            ProductUnknown => ProductUnknown,
            #[serde(deserialize_with = "ignore")]
            ProductChanged => ProductChanged,
            #[serde(deserialize_with = "ignore")]
            NotEnoughStaff => NotEnoughStaff,
            ProductOfFacility { #[serde(flatten)] room: Option<Room>, product: String } =>
                FacilityProduct { room, product },
            CustomInfrastRoomOperators {
                #[serde(flatten)] room: Option<Room>,
                names: Vec<String>,
                candidates: Option<Vec<String>>,
            } => RoomOperators { room, names, candidates },
            #[serde(alias = "RecruitRobotTag")]
            RecruitSpecialTag { tag: String } => RecruitTip(tag),
            RecruitResult { level: u32, tags: Vec<String> } => {
                if level > 6 {
                    return None;
                }
                RecruitResult { level, tags }
            },
            RecruitTagsSelected { tags: Vec<String> } => TagsSelected(tags),
            RecruitTagsRefreshed { count: u32 } => TagRefreshCount(count),
            StageInfo { name: String } => CombatStarted(name),
            #[serde(deserialize_with = "ignore")]
            StageInfoError => StageInfoError,
            RoguelikeInvestment { count: i64, total: Option<i64>, deposit: Option<i64> } =>
                Investment { count, total, deposit },
            // OCR can produce a number, a string or no reading.
            RoguelikeSettlement { #[serde(default)] exp: Value } => Settlement {
                exp: exp.as_i64().or_else(|| exp.as_str()?.trim().parse().ok()),
            },
            BattleFormation { formation: Vec<String> } => Formation(formation),
            BattleFormationSelected { selected: String } => FormationSelected(selected),
            CopilotAction { action: String, target: String } => CopilotAction { action, target },
            #[serde(rename = "SSSStage")]
            SssStage { stage: String } => SssStage(stage),
            #[serde(rename = "SSSSettlement")]
            SssSettlement(details: Option<SettlementReason>) => SssSettlement(
                details.and_then(|d| d.why).or_else(|| content["why"].as_str().map(str::to_owned))?
            ),
            #[serde(rename = "SSSGamePass", deserialize_with = "ignore")]
            SssGamePass => SssPassed,
            #[serde(deserialize_with = "ignore")]
            UnsupportedLevel => UnsupportedLevel,
            DepotInfo { done: bool, data: String } => Depot(maa_run_types::Depot {
                done,
                data: serde_json::from_str(&data).ok()?,
            }),
            OperBoxInfo(result: maa_run_types::OperBox) => OperBox(result),
        }),
    )
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_types::MessageKind::*;
    use serde_json::json;

    use super::*;

    #[test]
    fn count_only_confirmed_actions() {
        let start = |task| json!({"subtask":"ProcessTask", "details":{"task":task}});
        for step in ["StartButton2", "AnnihilationConfirm"] {
            assert_eq!(
                event(SubTaskStart, &start(step), None),
                Some(CoreEvent::BattleStarted)
            );
            assert_eq!(event(SubTaskCompleted, &start(step), None), None);
        }
        let extra = |what, details| {
            event(
                SubTaskExtraInfo,
                &json!({"what":what, "details":details}),
                None,
            )
        };
        let unknown = Some(CoreEvent::Unknown(SubTaskExtraInfo));
        let malformed = Some(CoreEvent::Malformed(SubTaskExtraInfo));
        assert_eq!(extra("StartButton2", json!({})), unknown);
        assert_eq!(extra("FightTimes", json!({"times_finished":3})), malformed);
        assert_eq!(event(SubTaskStart, &start("UseMedicine"), None), None);
        assert_eq!(extra("UseMedicine", json!({"count":2})), malformed);
        assert_eq!(
            extra("UseMedicine", json!({"count":2,"is_expiring":false})),
            Some(CoreEvent::MedicineUsed {
                count: 2,
                expiring: false
            })
        );
        for step in ["OfflineConfirm", "OfflineConfirmAfterBattle"] {
            for task in [TaskType::Fight, TaskType::StartUp] {
                let offline = event(SubTaskStart, &start(step), Some(task));
                assert_eq!(
                    offline,
                    Some(CoreEvent::GameOffline {
                        during_login: task == TaskType::StartUp,
                        after_battle: step == "OfflineConfirmAfterBattle",
                    })
                );
            }
        }
    }

    #[test]
    fn optional_and_nested_details() {
        let info = |content| event(SubTaskExtraInfo, &content, None);
        for details in [
            json!({"what":"ProductChanged"}),
            json!({"what":"ProductChanged","details":{"ignored":true}}),
        ] {
            assert_eq!(info(details), Some(CoreEvent::ProductChanged));
        }
        assert_eq!(
            info(json!({"what":"SSSSettlement","why":"done"})),
            Some(CoreEvent::SssSettlement("done".into()))
        );
        assert_eq!(
            info(json!({"what":"RoguelikeSettlement","details":{"exp":" 42 "}})),
            Some(CoreEvent::Settlement { exp: Some(42) })
        );
        assert_eq!(
            info(json!({"what":"ProductOfFacility","details":{"product":"gold"}})),
            Some(CoreEvent::FacilityProduct {
                room: None,
                product: "gold".into()
            })
        );
        assert_eq!(
            info(
                json!({"what":"StageDrops","details":{"stage":{"stageCode":"1-7"},"drops":[{"itemName":"rock","quantity":2}]}})
            ),
            Some(CoreEvent::StageDrops {
                stage: Some("1-7".into()),
                drops: vec![StageDrop {
                    id: None,
                    name: "rock".into(),
                    quantity: 2
                }]
            })
        );
    }

    #[test]
    fn recognition_only_keeps_results() {
        for (what, details, expected) in [
            (
                "DepotInfo",
                json!({"done":true,"data":r#"{"4001":123}"#}),
                json!({"depot":{"done":true,"data":{"4001":123}}}),
            ),
            (
                "OperBoxInfo",
                json!({"done":false,"all_opers":[],"own_opers":[],"uuid":"secret"}),
                json!({"oper_box":{"done":false,"all_opers":[],"own_opers":[]}}),
            ),
        ] {
            let content = json!({"what":what,"details":details,"uuid":"secret"});
            assert_eq!(json!(event(SubTaskExtraInfo, &content, None)), expected);
        }
    }
}
