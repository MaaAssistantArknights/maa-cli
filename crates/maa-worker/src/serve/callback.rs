//! Convert MaaCore callbacks into events for clients and the executor.

use maa_callback::{
    Callback, ConnectionInfo, Experience, ExtraInfo, Failure, Message, Step, StepName, SubTask,
    SubTaskError, SubTaskStart,
};
use maa_run_types::{ConnectionEvent, ConnectionFailure, CoreEvent, StageDrop};
use maa_types::{MessageKind, TaskType};

pub(super) fn event(callback: Callback, running: Option<TaskType>) -> Option<CoreEvent> {
    use CoreEvent::*;

    let task = || {
        callback
            .task_chain
            .as_deref()
            .and_then(|s| s.parse().ok())
            .or(running)
    };
    Some(match callback.message {
        Message::InitFailed => InitializationFailed,
        Message::ConnectionInfo(info) => connection(info, callback.why),
        Message::TaskChainStart => {
            task().map_or(Malformed(MessageKind::TaskChainStart), TaskStarted)
        }
        Message::TaskChainCompleted => {
            task().map_or(Malformed(MessageKind::TaskChainCompleted), TaskCompleted)
        }
        Message::TaskChainStopped => {
            task().map_or(Malformed(MessageKind::TaskChainStopped), TaskStopped)
        }
        Message::TaskChainError => {
            task().map_or(Malformed(MessageKind::TaskChainError), TaskFailed)
        }
        Message::AllTasksCompleted => AllTasksCompleted,
        Message::SubTaskError(error) => failure(error, callback.why),
        Message::SubTaskStart(start) => return step(start, task()),
        Message::SubTaskExtraInfo(extra) => {
            info(extra, callback.why).unwrap_or(Malformed(MessageKind::SubTaskExtraInfo))
        }
        Message::Unknown(id) => Unknown(MessageKind::Unknown(id)),
        Message::Malformed(kind) => Malformed(kind),
        Message::InternalError
        | Message::TaskChainExtraInfo
        | Message::SubTaskCompleted
        | Message::SubTaskStopped
        | Message::AsyncCallInfo(_)
        | Message::Destroyed
        | Message::ReportRequest(_) => return None,
    })
}

fn connection(info: ConnectionInfo, reason: Option<String>) -> CoreEvent {
    use ConnectionEvent::*;
    use ConnectionFailure::*;

    let reason = reason.filter(|s| !s.is_empty());
    CoreEvent::Connection(match info {
        ConnectionInfo::UuidGot => UuidGot,
        ConnectionInfo::ConnectFailed => Failed(ConnectFailed { reason }),
        ConnectionInfo::ResolutionGot { width, height } => ResolutionGot { width, height },
        ConnectionInfo::UnsupportedResolution(size) => Failed(UnsupportedResolution {
            reason,
            size: size.and_then(|size| size.width.zip(size.height)),
        }),
        ConnectionInfo::ResolutionError => Failed(ResolutionError { reason }),
        ConnectionInfo::Connected => Connected,
        ConnectionInfo::Disconnect => Disconnect,
        ConnectionInfo::ResolutionChanged => ResolutionChanged,
        ConnectionInfo::Reconnecting { times } => Reconnecting { times },
        ConnectionInfo::Reconnected => Reconnected,
        ConnectionInfo::ScreencapFailed => ScreencapFailed,
        ConnectionInfo::FastestWayToScreencap { method, cost } => {
            FastestWayToScreencap { method, cost }
        }
        ConnectionInfo::ScreencapCost { avg, min, max } => ScreencapCost { avg, min, max },
        ConnectionInfo::TouchModeNotAvailable => Failed(TouchModeNotAvailable),
        ConnectionInfo::UnsupportedPlayTools => Failed(UnsupportedPlayTools { reason }),
        ConnectionInfo::Unknown => return CoreEvent::Unknown(MessageKind::ConnectionInfo),
    })
}

fn failure(error: SubTaskError, why: Option<String>) -> CoreEvent {
    use CoreEvent::*;

    if error.what == Some(Failure::CopilotFileReadError) {
        return CopilotFileReadError;
    }
    let malformed = Malformed(MessageKind::SubTaskError);
    match error.subtask {
        Some(SubTask::StartGameTask) => GameStartFailed,
        Some(SubTask::AutoRecruitTask) => why.map_or(malformed, RecruitFailed),
        Some(SubTask::RecognizeDrops) => DropRecognitionFailed,
        Some(SubTask::ReportToPenguinStats) => PenguinReportFailed,
        Some(SubTask::CheckStageValid) => InvalidStage,
        Some(SubTask::ProcessTask | SubTask::Unknown) => Unknown(MessageKind::SubTaskError),
        None => malformed,
    }
}

fn step(start: SubTaskStart, task: Option<TaskType>) -> Option<CoreEvent> {
    use CoreEvent::*;

    let process = start.subtask == Some(SubTask::ProcessTask);
    let Some(Step {
        task: Some(step),
        exec_times,
    }) = start.details
    else {
        return process.then_some(Malformed(MessageKind::SubTaskStart));
    };
    Some(match step {
        // StartUp dismisses this dialog itself and continues logging in.
        StepName::OfflineConfirm | StepName::OfflineConfirmAfterBattle => GameOffline {
            during_login: task == Some(TaskType::StartUp),
            after_battle: matches!(step, StepName::OfflineConfirmAfterBattle),
        },
        _ if !process => return None,
        // Only the confirmation in SubTaskExtraInfo accounts for medicine.
        StepName::UseMedicine => return None,
        StepName::StartButton2 | StepName::AnnihilationConfirm => BattleStarted,
        StepName::StoneConfirm => StoneUsed(exec_times),
        StepName::AbandonAction => AutoDeployFailed,
        StepName::RecruitRefreshConfirm => TagsRefreshed,
        StepName::RecruitConfirm => Recruited,
        StepName::InfrastDormDoubleConfirmButton => DormDoubleConfirmed,
        StepName::StartExplore => ExplorationStarted(exec_times),
        StepName::ExitThenAbandon => ExplorationAbandoned,
        StepName::AbandonConfirm => AbandonConfirmed,
        StepName::ExitThenConfirm => ExplorationConfirmed,
        StepName::GamePass => ExplorationPassed,
        StepName::MissionFailedFlag2 => ExplorationFailed,
        StepName::MissionCompletedFlag => MissionCompleted,
        StepName::MissionFailedFlag => MissionFailed,
        StepName::StageTraderEnter => TraderEntered,
        StepName::StageSafeHouseEnter => SafeHouseEntered,
        StepName::StageCombatOpsEnter | StepName::StageCombatDpsEnter => CombatEntered,
        StepName::StageEmergencyOps | StepName::StageEmergencyDps => EmergencyEntered,
        StepName::StageDreadfulFoe | StepName::StageDreadfulFoe5Enter => DreadfulFoe,
        StepName::StageTraderInvestSystemFull => InvestmentFull,
        StepName::StageTraderSpecialShoppingAfterRefresh => SpecialItemBought,
        StepName::BattleStartAll => MissionStarted,
        StepName::Unknown => Unknown(MessageKind::SubTaskStart),
    })
}

fn info(extra: ExtraInfo, why: Option<String>) -> Option<CoreEvent> {
    use CoreEvent::*;

    Some(match extra {
        ExtraInfo::AccountSwitch { account_name } => AccountSwitched(account_name),
        ExtraInfo::FightTimes { series } => BattleSeries(series),
        ExtraInfo::StageDrops { stage, drops } => StageDrops {
            stage: stage.and_then(|s| s.code),
            drops: drops
                .into_iter()
                .map(|item| StageDrop {
                    id: item.item_id,
                    name: item.item_name,
                    quantity: item.quantity,
                })
                .collect(),
        },
        ExtraInfo::SanityBeforeStage {
            current_sanity,
            max_sanity,
        } => Sanity {
            current: current_sanity,
            max: max_sanity,
        },
        ExtraInfo::UseMedicine { count, is_expiring } => MedicineUsed {
            count,
            expiring: is_expiring,
        },
        ExtraInfo::EnterFacility(room) => EnteredFacility(room),
        ExtraInfo::ProductIncorrect => ProductIncorrect,
        ExtraInfo::ProductUnknown => ProductUnknown,
        ExtraInfo::ProductChanged => ProductChanged,
        ExtraInfo::NotEnoughStaff => NotEnoughStaff,
        ExtraInfo::ProductOfFacility { room, product } => FacilityProduct { room, product },
        ExtraInfo::CustomInfrastRoomOperators {
            room,
            names,
            candidates,
        } => RoomOperators {
            room,
            names,
            candidates,
        },
        ExtraInfo::RecruitSpecialTag { tag } | ExtraInfo::RecruitRobotTag { tag } => {
            RecruitTip(tag)
        }
        ExtraInfo::RecruitResult { level, tags } => {
            if level > 6 {
                return None;
            }
            RecruitResult { level, tags }
        }
        ExtraInfo::RecruitTagsSelected { tags } => TagsSelected(tags),
        ExtraInfo::RecruitTagsRefreshed { count } => TagRefreshCount(count),
        ExtraInfo::StageInfo { name } => CombatStarted(name),
        ExtraInfo::StageInfoError => StageInfoError,
        ExtraInfo::RoguelikeInvestment {
            count,
            total,
            deposit,
        } => Investment {
            count,
            total,
            deposit,
        },
        ExtraInfo::RoguelikeSettlement { exp } => Settlement {
            exp: exp.and_then(|value| match value {
                Experience::Number(n) => Some(n),
                Experience::Text(text) => text.trim().parse().ok(),
                Experience::Unreadable(_) => None,
            }),
        },
        ExtraInfo::BattleFormation { formation } => Formation(formation),
        ExtraInfo::BattleFormationSelected { selected } => FormationSelected(selected),
        ExtraInfo::CopilotAction { action, target } => CopilotAction { action, target },
        ExtraInfo::SssStage { stage } => SssStage(stage),
        ExtraInfo::SssSettlement(details) => SssSettlement(details.and_then(|d| d.why).or(why)?),
        ExtraInfo::SssGamePass => SssPassed,
        ExtraInfo::UnsupportedLevel => UnsupportedLevel,
        ExtraInfo::DepotInfo { done, data } => Depot(maa_run_types::Depot { done, data }),
        ExtraInfo::OperBoxInfo(result) => OperBox(result),
        ExtraInfo::Unknown => Unknown(MessageKind::SubTaskExtraInfo),
    })
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_types::MessageKind::*;
    use serde_json::json;

    use super::{Callback, CoreEvent, MessageKind, StageDrop, TaskType};

    fn event(
        kind: MessageKind,
        content: &serde_json::Value,
        running: Option<TaskType>,
    ) -> Option<CoreEvent> {
        let callback = Callback::decode(kind, &content.to_string()).unwrap();
        super::event(callback, running)
    }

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
