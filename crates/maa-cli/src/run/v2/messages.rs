//! Display local and subscribed MaaCore events in the same way.

use log::{Level, log, trace};
use maa_run_types::callback::{
    ConnectionInfo, Event, EventKind, ExtraInfo, Failure, Resolution, StepName, SubTask,
    SubTaskError, TaskChainAction, TaskChainInfo,
};

pub fn log(message: &Event) {
    match describe(message) {
        Some((level, text)) => log!(level, "{text}"),
        None => trace!("{message:?}"),
    }
}

fn describe(event: &Event) -> Option<(Level, String)> {
    use EventKind::*;
    use Level::*;

    let task = event.task_chain.as_deref().unwrap_or("Task");
    let why = event.why.as_deref().filter(|why| !why.is_empty());
    Some(match &event.kind {
        InternalError => (Error, "MaaCore internal error".into()),
        InitFailed { what } => (Error, match why.or(what.as_deref()) {
            Some(reason) => format!("InitializationError: {reason}"),
            None => "InitializationError".into(),
        }),
        ConnectionInfo(info) => return describe_connection(info, why),
        AllTasksCompleted { .. } => (Info, "AllTasksCompleted".into()),
        TaskChainStart => (Info, format!("{task} Start")),
        TaskChainCompleted => (Info, format!("{task} Completed")),
        TaskChainStopped => (Warn, format!("{task} Stopped")),
        TaskChainError { error } => (Error, match error.as_deref().or(why) {
            Some(reason) => format!("{task} Error: {reason}"),
            None => format!("{task} Error"),
        }),
        TaskChainExtraInfo(TaskChainInfo {
            what: Some(TaskChainAction::RoutingRestart),
            node_cost: Some(node_cost),
        }) => {
            let reason = match why {
                Some("TooManyBattlesAhead") => "too many battles ahead",
                Some(reason) => reason,
                None => "route rejected",
            };
            (
                Info,
                format!("Restarting exploration: {reason} (node cost {node_cost})"),
            )
        }
        SubTaskStart(_) => return describe_step(event),
        SubTaskError(error) => return describe_failure(error, why),
        SubTaskExtraInfo(info) => return describe_extra(info, why),
        TaskChainExtraInfo(_)
        | SubTaskCompleted(_)
        | SubTaskStopped(_)
        | Unknown { .. }
        | Malformed(_) => return None,
    })
}

fn describe_failure(error: &SubTaskError, why: Option<&str>) -> Option<(Level, String)> {
    let text = match &error.what {
        Some(Failure::CopilotFileReadError) => "CopilotFileReadError".into(),
        Some(Failure::UnknownTask) => {
            let tasks = error
                .details
                .as_ref()
                .and_then(|d| d.tasks.as_deref())
                .unwrap_or_default();
            format!("Unknown tasks in resources: {}", join(tasks))
        }
        _ => match error.subtask.as_ref()? {
            SubTask::StartGameTask => "FailedToStartGame".into(),
            SubTask::AutoRecruitTask => format!("{} HasReturned", why?),
            SubTask::RecognizeDrops => "FailedToRecognizeDrops".into(),
            SubTask::ReportToPenguinStats => "FailedToReportToPenguinStats".into(),
            SubTask::ReportToYituliu => "FailedToReportToYituliu".into(),
            SubTask::CheckStageValid => "TheEX".into(),
            SubTask::ProcessTask | SubTask::Unknown(_) => return None,
        },
    };
    Some((Level::Error, text))
}

fn describe_step(event: &Event) -> Option<(Level, String)> {
    use Level::*;
    use StepName::*;

    if event.is_game_offline() {
        return Some((
            Warn,
            if event.offline_prompt() == Some(&OfflineConfirmAfterBattle) {
                "GameOffline after battle".into()
            } else {
                "GameOffline".into()
            },
        ));
    }
    if event.is_battle_start() {
        return Some((Info, "Mission started".into()));
    }
    let step = event.process_step()?;
    Some(match step.task.as_ref()? {
        StoneConfirm => (Info, format!("Use {} stones", step.exec_times?)),
        AbandonAction => (Warn, "PRTS error".into()),
        RecruitRefreshConfirm => (Info, "Refresh Tags".into()),
        RecruitConfirm => (Info, "Recruit".into()),
        InfrastDormDoubleConfirmButton => (Warn, "InfrastDormDoubleConfirmed".into()),
        StartExplore => (
            Info,
            format!("Start exploration {} times", step.exec_times?),
        ),
        ExitThenAbandon => (Info, "Exploration Abandoned".into()),
        ExitThenConfirm => (Info, "ExplorationConfirmed".into()),
        GamePass => (Info, "RoguelikeGamePass".into()),
        MissionCompletedFlag => (Info, "MissionCompleted".into()),
        MissionFailedFlag => (Info, "MissionFailed".into()),
        StageTraderEnter => (Info, "StageTraderEnter".into()),
        StageSafeHouseEnter => (Info, "StageSafeHouseEnter".into()),
        StageCombatOpsEnter | StageCombatDpsEnter => (Info, "StageCombatOpsEnter".into()),
        StageEmergencyOps | StageEmergencyDps => (Info, "EmergencyOpsEnter".into()),
        StageDreadfulFoe | StageDreadfulFoe5Enter => (Info, "DreadfulFoe".into()),
        StageTraderInvestSystemFull => (Warn, "TraderInvestSystemFull".into()),
        StageTraderSpecialShoppingAfterRefresh => (Info, "RoguelikeSpecialItemBought".into()),
        BattleStartAll => (Info, "MissionStart".into()),
        _ => return None,
    })
}

fn describe_extra(info: &ExtraInfo, why: Option<&str>) -> Option<(Level, String)> {
    use ExtraInfo::*;
    use Level::*;

    Some(match info {
        AccountSwitch { account_name } => (Info, format!("Switched to account {account_name}")),
        UseMedicine { count, is_expiring } => {
            let kind = if *is_expiring {
                "expiring medicine"
            } else {
                "medicine"
            };
            (Info, format!("Use {count} {kind}"))
        }
        SanityBeforeStage {
            current_sanity,
            max_sanity,
        } => (
            Info,
            format!("Current sanity: {current_sanity}/{max_sanity}"),
        ),
        StageDrops { drops, .. } => {
            let items: Vec<_> = drops
                .iter()
                .map(|item| format!("{} × {}", item.item_name, item.quantity))
                .collect();
            (Info, format!("Drops: {}", join(&items)))
        }
        RecruitRobotTag { tag } | RecruitSpecialTag { tag } => {
            (Info, format!("RecruitingTips: {tag}"))
        }
        RecruitResult { level, tags } => {
            let stars = "★".repeat(*level as usize);
            (Info, format!("RecruitResult: {stars} {}", join(tags)))
        }
        RecruitTagsSelected { tags } => (Info, format!("RecruitTagsSelected: {}", join(tags))),
        RecruitTagsRefreshed { count } => (Info, format!("RecruitTagsRefreshed: {count} times")),
        EnterFacility(room) => (
            Info,
            format!("EnterFacility {} #{}", room.facility, room.index),
        ),
        ProductIncorrect => (Warn, "ProductIncorrect".into()),
        ProductUnknown => (Error, "ProductUnknown".into()),
        ProductChanged => (Info, "ProductChanged".into()),
        NotEnoughStaff => (Error, "NotEnoughStaff".into()),
        ProductOfFacility { product, .. } => (Info, format!("ProductOfFacility: {product}")),
        CustomInfrastRoomOperators { names, .. } => {
            (Info, format!("CustomInfrastRoomOperators: {}", join(names)))
        }
        StageInfo { name } => (Info, format!("StartCombat {name}")),
        StageInfoError => (Error, "StageInfoError".into()),
        RoguelikeInvestment {
            count,
            total: Some(total),
            deposit: Some(deposit),
        } => (
            Info,
            format!("Deposit {count} / {total} / {deposit} originium ingots"),
        ),
        RoguelikeSettlement { exp: Some(exp) } => {
            (Info, format!("Gain {exp} exp during this exploration"))
        }
        BattleFormation { formation } => (Info, format!("BattleFormation {}", join(formation))),
        BattleFormationSelected { selected } => {
            (Info, format!("BattleFormationSelected {selected}"))
        }
        CopilotAction { action, target } => (Info, format!("CurrentSteps {action} {target}")),
        SssStage { stage } => (Info, format!("CurrentStage {stage}")),
        SssSettlement(details) => {
            let reason = details.as_ref().and_then(|d| d.why.as_deref()).or(why)?;
            (Info, format!("SSSSettlement {reason}"))
        }
        SssGamePass => (Info, "SSSGamePass".into()),
        UnsupportedLevel => (Error, "UnsupportedLevel".into()),
        DepotInfo(result) => (
            Info,
            format!("Depot: {}", serde_json::to_string_pretty(result).ok()?),
        ),
        OperBoxInfo(result) => (
            Info,
            format!("OperBox: {}", serde_json::to_string_pretty(result).ok()?),
        ),
        ExceededLimit {
            task,
            exec_times,
            max_times,
        } => (
            Debug,
            format!("{task:?} reached its execution limit ({exec_times}/{max_times})"),
        ),
        Unknown
        | FightTimes { .. }
        | RoguelikeInvestment { .. }
        | RoguelikeSettlement { exp: None } => return None,
    })
}

fn describe_connection(event: &ConnectionInfo, why: Option<&str>) -> Option<(Level, String)> {
    use ConnectionInfo::*;
    use Level::*;

    if let Some(problem) = event.failure(why) {
        let text = if matches!(event, ConnectFailed) {
            format!("{problem}. Please check your connection settings")
        } else {
            problem
        };
        return Some((Error, text));
    }

    Some(match event {
        UuidGot => (Debug, "Got UUID".into()),
        ResolutionGot { width, height } => (Debug, format!("Got Resolution: {width} × {height}")),
        Connected => (Info, "Connected".into()),
        Disconnect => (Warn, "Disconnected".into()),
        ResolutionChanged(Some(Resolution {
            width: Some(width),
            height: Some(height),
        })) => (Warn, format!("Resolution changed to {width} × {height}")),
        ResolutionChanged(_) => (Warn, "Resolution changed".into()),
        MuMuExtrasInputStatus {
            available,
            deferred,
        } => {
            let status = if *deferred {
                "pending"
            } else if *available {
                "active"
            } else {
                "unavailable"
            };
            (Debug, format!("MuMu enhanced input: {status}"))
        }
        Reconnecting { times } => (Warn, format!("Reconnect {times} times")),
        Reconnected => (Info, "ReconnectSuccess".into()),
        ScreencapFailed => (Error, "ScreencapFailed".into()),
        FastestWayToScreencap { method, cost } => {
            (Info, format!("FastestWayToScreencap {method} {cost}"))
        }
        ScreencapCost { avg, min, max, .. } => {
            (Debug, format!("ScreencapCost {avg} ({min} ~ {max})"))
        }
        _ => return None,
    })
}

fn join(names: &[String]) -> String {
    if names.is_empty() {
        "none".to_owned()
    } else {
        names.join(", ")
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_run_types::callback::{
        Callback, MessageKind,
        MessageKind::{
            ConnectionInfo, InternalError, SubTaskError, SubTaskExtraInfo, SubTaskStart,
            TaskChainError, TaskChainExtraInfo, TaskChainStart, TaskChainStopped,
        },
    };

    use super::*;

    fn event(kind: MessageKind, text: &str) -> Event {
        let Callback::Event(event) = Callback::decode(kind, text).unwrap() else {
            panic!("expected event");
        };
        event
    }

    #[test]
    fn user_messages() {
        use Level::*;

        for (kind, raw, level, text) in [
            (
                TaskChainStart,
                r#"{"taskchain":"Fight"}"#,
                Info,
                "Fight Start",
            ),
            (
                TaskChainStopped,
                r#"{"taskchain":"Fight"}"#,
                Warn,
                "Fight Stopped",
            ),
            (
                TaskChainError,
                r#"{"taskchain":"Fight"}"#,
                Error,
                "Fight Error",
            ),
            (
                TaskChainError,
                r#"{"taskchain":"Fight","details":{"error":"OutOfMemory"}}"#,
                Error,
                "Fight Error: OutOfMemory",
            ),
            (InternalError, "{}", Error, "MaaCore internal error"),
            (
                TaskChainExtraInfo,
                r#"{"what":"RoutingRestart","why":"TooManyBattlesAhead","node_cost":30}"#,
                Info,
                "Restarting exploration: too many battles ahead (node cost 30)",
            ),
            (
                SubTaskStart,
                r#"{"details":{"task":"OfflineConfirm"}}"#,
                Warn,
                "GameOffline",
            ),
            (
                SubTaskStart,
                r#"{"details":{"task":"OfflineConfirmAfterBattle"}}"#,
                Warn,
                "GameOffline after battle",
            ),
            (ConnectionInfo, r#"{"what":"UuidGot"}"#, Debug, "Got UUID"),
            (
                ConnectionInfo,
                r#"{"what":"Disconnect"}"#,
                Warn,
                "Disconnected",
            ),
            (
                ConnectionInfo,
                r#"{"what":"ResolutionGot","details":{"width":1920,"height":1080}}"#,
                Debug,
                "Got Resolution: 1920 × 1080",
            ),
            (
                ConnectionInfo,
                r#"{"what":"UnsupportedResolution","why":"Not 16:9","details":{"width":1920,"height":1200}}"#,
                Error,
                "UnsupportedResolution: Not 16:9 (1920 × 1200)",
            ),
            (
                SubTaskExtraInfo,
                r#"{"what":"AccountSwitch","details":{"account_name":"1234"}}"#,
                Info,
                "Switched to account 1234",
            ),
            (
                SubTaskStart,
                r#"{"subtask":"ProcessTask","details":{"task":"StartButton2"}}"#,
                Info,
                "Mission started",
            ),
            (
                SubTaskError,
                r#"{"what":"UnknownTask","details":{"tasks":["Fight@Node"]}}"#,
                Error,
                "Unknown tasks in resources: Fight@Node",
            ),
            (
                SubTaskExtraInfo,
                r#"{"what":"UseMedicine","details":{"count":2,"is_expiring":true}}"#,
                Info,
                "Use 2 expiring medicine",
            ),
            (
                SubTaskExtraInfo,
                r#"{"what":"StageDrops","details":{"drops":[{"itemName":"LMD","quantity":240}]}}"#,
                Info,
                "Drops: LMD × 240",
            ),
            (
                SubTaskExtraInfo,
                r#"{"what":"StageDrops","details":{"drops":[]}}"#,
                Info,
                "Drops: none",
            ),
            (
                SubTaskExtraInfo,
                r#"{"what":"RecruitResult","details":{"level":4,"tags":["Healing","Support"]}}"#,
                Info,
                "RecruitResult: ★★★★ Healing, Support",
            ),
            (
                SubTaskExtraInfo,
                r#"{"what":"RoguelikeSettlement","details":{"exp":" 100 "}}"#,
                Info,
                "Gain 100 exp during this exploration",
            ),
            (
                SubTaskExtraInfo,
                r#"{"what":"BattleFormation","details":{"formation":["A","B"]}}"#,
                Info,
                "BattleFormation A, B",
            ),
            (
                SubTaskExtraInfo,
                r#"{"what":"SSSGamePass"}"#,
                Info,
                "SSSGamePass",
            ),
            (
                SubTaskExtraInfo,
                r#"{"what":"SSSSettlement","why":"done"}"#,
                Info,
                "SSSSettlement done",
            ),
        ] {
            let message = event(kind, raw);
            assert_eq!(
                describe(&message),
                Some((level, text.to_owned())),
                "{message:?}"
            );
        }

        for (kind, raw) in [
            (
                SubTaskStart,
                r#"{"taskchain":"StartUp","details":{"task":"OfflineConfirm"}}"#,
            ),
            (
                SubTaskStart,
                r#"{"taskchain":"StartUp","details":{"task":"OfflineConfirmAfterBattle"}}"#,
            ),
            (
                SubTaskExtraInfo,
                r#"{"what":"FightTimes","details":{"series":2}}"#,
            ),
            (SubTaskExtraInfo, r#"{"what":"NewTag"}"#),
            (SubTaskExtraInfo, r#"{"what":"UseMedicine"}"#),
        ] {
            assert_eq!(describe(&event(kind, raw)), None);
        }
    }
}
