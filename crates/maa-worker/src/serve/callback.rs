//! Translate only recognized observations. The callback envelope never leaves this process.

use maa_run_types::{ConnectionEvent, ConnectionFailure, CoreEvent, Room, StageDrop, mask};
use maa_types::{MessageKind, TaskType};
use serde::Deserialize;
use serde_json::Value;

pub(super) fn event(
    kind: MessageKind,
    content: &Value,
    running: Option<TaskType>,
) -> Option<CoreEvent> {
    use CoreEvent::*;

    let task = || {
        content["taskchain"]
            .as_str()
            .and_then(|name| name.parse().ok())
            .or(running)
    };
    Some(match kind {
        MessageKind::InitFailed => InitializationFailed,
        MessageKind::ConnectionInfo => Connection(connection(content)?),
        MessageKind::TaskChainStart => TaskStarted(task()?),
        MessageKind::TaskChainCompleted => TaskCompleted(task()?),
        MessageKind::TaskChainStopped => TaskStopped(task()?),
        MessageKind::TaskChainError => TaskFailed(task()?),
        MessageKind::AllTasksCompleted => AllTasksCompleted,
        MessageKind::SubTaskError => return failure(content),
        MessageKind::SubTaskStart => return step(content, task()),
        MessageKind::SubTaskExtraInfo => return info(content),
        _ => return None,
    })
}

fn connection(content: &Value) -> Option<ConnectionEvent> {
    use ConnectionEvent::*;
    use ConnectionFailure::*;

    let details = &content["details"];
    let number = |key: &str| details[key].as_i64();
    // Only publish fixed controller diagnostics. Other text can contain commands or identifiers.
    let reason = |known: &[&str]| {
        let why = content["why"].as_str()?;
        known.contains(&why).then(|| why.to_owned())
    };
    Some(match content["what"].as_str()? {
        "UuidGot" => UuidGot,
        "ConnectFailed" => Failed(ConnectFailed {
            reason: reason(CONNECT_FAILURE_REASONS),
        }),
        "ResolutionGot" => ResolutionGot {
            width: number("width")?,
            height: number("height")?,
        },
        "UnsupportedResolution" => Failed(UnsupportedResolution {
            reason: reason(&["Low screen resolution", "Not 16:9"]),
            size: number("width").zip(number("height")),
        }),
        "ResolutionError" => Failed(ResolutionError {
            reason: reason(&["Display command failed to exec", "Get resolution failed"]),
        }),
        "Connected" => Connected,
        "Disconnect" => Disconnect,
        "ResolutionChanged" => ResolutionChanged,
        "Reconnecting" => Reconnecting {
            times: number("times")?,
        },
        "Reconnected" => Reconnected,
        "ScreencapFailed" => ScreencapFailed,
        "FastestWayToScreencap" => FastestWayToScreencap {
            method: details["method"].as_str()?.to_owned(),
            cost: number("cost")?,
        },
        "ScreencapCost" => ScreencapCost {
            avg: number("avg")?,
            min: number("min")?,
            max: number("max")?,
        },
        "TouchModeNotAvailable" => Failed(TouchModeNotAvailable),
        "UnsupportedPlayTools" => Failed(UnsupportedPlayTools {
            reason: reason(&["NeedUpgrade"]),
        }),
        _ => return None,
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

fn failure(content: &Value) -> Option<CoreEvent> {
    use CoreEvent::*;

    if content["what"] == "CopilotFileReadError" {
        return Some(CopilotFileReadError);
    }
    Some(match content["subtask"].as_str()? {
        "StartGameTask" => GameStartFailed,
        "AutoRecruitTask" => RecruitFailed(content["why"].as_str()?.to_owned()),
        "RecognizeDrops" => DropRecognitionFailed,
        "ReportToPenguinStats" => PenguinReportFailed,
        "CheckStageValid" => InvalidStage,
        _ => return None,
    })
}

fn count(value: &Value) -> Option<u32> {
    value.as_u64()?.try_into().ok()
}

fn step(content: &Value, task: Option<TaskType>) -> Option<CoreEvent> {
    use CoreEvent::*;

    let details = &content["details"];
    let times = || count(&details["exec_times"]);
    Some(match details["task"].as_str()? {
        // StartUp dismisses this dialog itself and continues logging in.
        name @ ("OfflineConfirm" | "OfflineConfirmAfterBattle") => GameOffline {
            during_login: task == Some(TaskType::StartUp),
            after_battle: name == "OfflineConfirmAfterBattle",
        },
        _ if content["subtask"] != "ProcessTask" => return None,
        "StartButton2" | "AnnihilationConfirm" => BattleStarted,
        "StoneConfirm" => StoneUsed(times()),
        "AbandonAction" => AutoDeployFailed,
        "RecruitRefreshConfirm" => TagsRefreshed,
        "RecruitConfirm" => Recruited,
        "InfrastDormDoubleConfirmButton" => DormDoubleConfirmed,
        "StartExplore" => ExplorationStarted(times()),
        "ExitThenAbandon" => ExplorationAbandoned,
        "AbandonConfirm" => AbandonConfirmed,
        "ExitThenConfirm" => ExplorationConfirmed,
        "GamePass" => ExplorationPassed,
        "MissionFailedFlag2" => ExplorationFailed,
        "MissionCompletedFlag" => MissionCompleted,
        "MissionFailedFlag" => MissionFailed,
        "StageTraderEnter" => TraderEntered,
        "StageSafeHouseEnter" => SafeHouseEntered,
        "StageCombatOpsEnter" | "StageCombatDpsEnter" => CombatEntered,
        "StageEmergencyOps" | "StageEmergencyDps" => EmergencyEntered,
        "StageDreadfulFoe" | "StageDreadfulFoe-5Enter" => DreadfulFoe,
        "StageTraderInvestSystemFull" => InvestmentFull,
        "StageTraderSpecialShoppingAfterRefresh" => SpecialItemBought,
        "BattleStartAll" => MissionStarted,
        _ => return None,
    })
}

fn info(content: &Value) -> Option<CoreEvent> {
    use CoreEvent::*;

    let details = &content["details"];
    let text = |key: &str| details[key].as_str().map(str::to_owned);
    let names = |key: &str| Vec::<String>::deserialize(&details[key]).ok();
    let number = |key: &str| details[key].as_i64();
    let room = || Room::deserialize(details).ok();
    Some(match content["what"].as_str()? {
        "AccountSwitch" => AccountSwitched(mask(details["account_name"].as_str()?)),
        "FightTimes" => BattleSeries(count(&details["series"])?),
        "StageDrops" => StageDrops {
            stage: details["stage"]["stageCode"].as_str().map(str::to_owned),
            drops: details["drops"]
                .as_array()?
                .iter()
                .map(|item| {
                    Some(StageDrop {
                        id: item["itemId"].as_str().map(str::to_owned),
                        name: item["itemName"].as_str()?.to_owned(),
                        quantity: count(&item["quantity"])?,
                    })
                })
                .collect::<Option<_>>()?,
        },
        "SanityBeforeStage" => Sanity {
            current: number("current_sanity")?,
            max: number("max_sanity")?,
        },
        // Starting the step alone does not mean that the medicine was used.
        "UseMedicine" => MedicineUsed {
            count: count(&details["count"])?,
            expiring: details["is_expiring"].as_bool()?,
        },
        "EnterFacility" => EnteredFacility(room()?),
        "ProductIncorrect" => ProductIncorrect,
        "ProductUnknown" => ProductUnknown,
        "ProductChanged" => ProductChanged,
        "NotEnoughStaff" => NotEnoughStaff,
        "ProductOfFacility" => FacilityProduct {
            room: room(),
            product: text("product")?,
        },
        "CustomInfrastRoomOperators" => RoomOperators {
            room: room(),
            names: names("names")?,
            candidates: names("candidates"),
        },
        "RecruitSpecialTag" | "RecruitRobotTag" => RecruitTip(text("tag")?),
        "RecruitResult" => RecruitResult {
            level: count(&details["level"]).filter(|&level| level <= 6)?,
            tags: names("tags")?,
        },
        "RecruitTagsSelected" => TagsSelected(names("tags")?),
        "RecruitTagsRefreshed" => TagRefreshCount(count(&details["count"])?),
        "StageInfo" => CombatStarted(text("name")?),
        "StageInfoError" => StageInfoError,
        "RoguelikeInvestment" => Investment {
            count: number("count")?,
            total: number("total"),
            deposit: number("deposit"),
        },
        "RoguelikeSettlement" if details.is_object() => Settlement {
            // MaaCore may return the recognized text or omit it entirely.
            exp: number("exp").or_else(|| details["exp"].as_str()?.trim().parse().ok()),
        },
        "BattleFormation" => Formation(names("formation")?),
        "BattleFormationSelected" => FormationSelected(text("selected")?),
        "CopilotAction" => CopilotAction {
            action: text("action")?,
            target: text("target")?,
        },
        "SSSStage" => SssStage(text("stage")?),
        "SSSSettlement" => {
            SssSettlement(text("why").or_else(|| content["why"].as_str().map(str::to_owned))?)
        }
        "SSSGamePass" => SssPassed,
        "UnsupportedLevel" => UnsupportedLevel,
        "DepotInfo" => Depot(maa_run_types::Depot {
            done: details["done"].as_bool()?,
            data: serde_json::from_str(details["data"].as_str()?).ok()?,
        }),
        "OperBoxInfo" => OperBox(maa_run_types::OperBox::deserialize(details).ok()?),
        _ => return None,
    })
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
        assert_eq!(extra("StartButton2", json!({})), None);
        assert_eq!(extra("FightTimes", json!({"times_finished":3})), None);
        assert_eq!(event(SubTaskStart, &start("UseMedicine"), None), None);
        assert_eq!(extra("UseMedicine", json!({"count":2})), None);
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
