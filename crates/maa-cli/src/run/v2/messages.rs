//! Render public observations from either a local run or the daemon.

use log::{Level, log, trace};
use maa_run_types::{ConnectionEvent, ConnectionFailure, CoreEvent};

pub fn log(message: &CoreEvent) {
    match describe(message) {
        Some((level, text)) => log!(level, "{text}"),
        None => trace!("{message:?}"),
    }
}

fn describe(message: &CoreEvent) -> Option<(Level, String)> {
    use CoreEvent::*;
    use Level::*;

    Some(match message {
        InitializationFailed => (Error, "InitializationError".into()),
        Connection(event) => return describe_connection(event),
        AllTasksCompleted => (Info, "AllTasksCompleted".into()),
        TaskStarted(task) => (Info, format!("{task} Start")),
        TaskCompleted(task) => (Info, format!("{task} Completed")),
        TaskStopped(task) => (Warn, format!("{task} Stopped")),
        TaskFailed(task) => (Error, format!("{task} Error")),
        GameOffline {
            during_login: true, ..
        } => return None,
        GameOffline {
            after_battle: true, ..
        } => (Warn, "GameOffline after battle".into()),
        GameOffline { .. } => (Warn, "GameOffline".into()),
        AccountSwitched(account) => (Info, format!("Switched to account {account}")),
        GameStartFailed => (Error, "FailedToStartGame".into()),
        CopilotFileReadError => (Error, "CopilotFileReadError".into()),
        RecruitFailed(reason) => (Error, format!("{reason} HasReturned")),
        DropRecognitionFailed => (Error, "FailedToRecognizeDrops".into()),
        PenguinReportFailed => (Error, "FailedToReportToPenguinStats".into()),
        InvalidStage => (Error, "TheEX".into()),
        AutoDeployFailed => (Warn, "PRTS error".into()),

        BattleStarted => (Info, "Mission started".into()),
        StoneUsed(Some(times)) => (Info, format!("Use {times} stones")),
        MedicineUsed { count, expiring } => {
            let kind = if *expiring {
                "expiring medicine"
            } else {
                "medicine"
            };
            (Info, format!("Use {count} {kind}"))
        }
        Sanity { current, max } => (Info, format!("Current sanity: {current}/{max}")),
        StageDrops { drops, .. } => {
            let items: Vec<_> = drops
                .iter()
                .map(|item| format!("{} × {}", item.name, item.quantity))
                .collect();
            (Info, format!("Drops: {}", join(&items)))
        }

        TagsRefreshed => (Info, "Refresh Tags".into()),
        Recruited => (Info, "Recruit".into()),
        RecruitTip(tag) => (Info, format!("RecruitingTips: {tag}")),
        RecruitResult { level, tags } => {
            let stars = "★".repeat(*level as usize);
            (Info, format!("RecruitResult: {stars} {}", join(tags)))
        }
        TagsSelected(tags) => (Info, format!("RecruitTagsSelected: {}", join(tags))),
        TagRefreshCount(count) => (Info, format!("RecruitTagsRefreshed: {count} times")),

        EnteredFacility(room) => (
            Info,
            format!("EnterFacility {} #{}", room.facility, room.index),
        ),
        ProductIncorrect => (Warn, "ProductIncorrect".into()),
        ProductUnknown => (Error, "ProductUnknown".into()),
        ProductChanged => (Info, "ProductChanged".into()),
        NotEnoughStaff => (Error, "NotEnoughStaff".into()),
        FacilityProduct { product, .. } => (Info, format!("ProductOfFacility: {product}")),
        RoomOperators { names, .. } => {
            (Info, format!("CustomInfrastRoomOperators: {}", join(names)))
        }
        DormDoubleConfirmed => (Warn, "InfrastDormDoubleConfirmed".into()),

        ExplorationStarted(Some(times)) => (Info, format!("Start exploration {times} times")),
        ExplorationAbandoned => (Info, "Exploration Abandoned".into()),
        ExplorationConfirmed => (Info, "ExplorationConfirmed".into()),
        ExplorationPassed => (Info, "RoguelikeGamePass".into()),
        MissionCompleted => (Info, "MissionCompleted".into()),
        MissionFailed => (Info, "MissionFailed".into()),
        TraderEntered => (Info, "StageTraderEnter".into()),
        SafeHouseEntered => (Info, "StageSafeHouseEnter".into()),
        CombatEntered => (Info, "StageCombatOpsEnter".into()),
        EmergencyEntered => (Info, "EmergencyOpsEnter".into()),
        DreadfulFoe => (Info, "DreadfulFoe".into()),
        InvestmentFull => (Warn, "TraderInvestSystemFull".into()),
        SpecialItemBought => (Info, "RoguelikeSpecialItemBought".into()),
        CombatStarted(stage) => (Info, format!("StartCombat {stage}")),
        StageInfoError => (Error, "StageInfoError".into()),
        Investment {
            count,
            total: Some(total),
            deposit: Some(deposit),
        } => (
            Info,
            format!("Deposit {count} / {total} / {deposit} originium ingots"),
        ),
        Settlement { exp: Some(exp) } => (Info, format!("Gain {exp} exp during this exploration")),

        MissionStarted => (Info, "MissionStart".into()),
        Formation(names) => (Info, format!("BattleFormation {}", join(names))),
        FormationSelected(name) => (Info, format!("BattleFormationSelected {name}")),
        CopilotAction { action, target } => (Info, format!("CurrentSteps {action} {target}")),
        SssStage(stage) => (Info, format!("CurrentStage {stage}")),
        SssSettlement(reason) => (Info, format!("SSSSettlement {reason}")),
        SssPassed => (Info, "SSSGamePass".into()),
        UnsupportedLevel => (Error, "UnsupportedLevel".into()),
        Depot(result) => (
            Info,
            format!("Depot: {}", serde_json::to_string_pretty(result).ok()?),
        ),
        OperBox(result) => (
            Info,
            format!("OperBox: {}", serde_json::to_string_pretty(result).ok()?),
        ),

        Unknown(_)
        | Malformed(_)
        | BattleSeries(_)
        | StoneUsed(None)
        | ExplorationStarted(None)
        | AbandonConfirmed
        | ExplorationFailed
        | Investment { .. }
        | Settlement { exp: None } => return None,
    })
}

fn describe_connection(event: &ConnectionEvent) -> Option<(Level, String)> {
    use ConnectionEvent::*;
    use Level::*;

    Some(match event {
        UuidGot => (Debug, "Got UUID".into()),
        Failed(problem @ ConnectionFailure::ConnectFailed { .. }) => (
            Error,
            format!("{problem}. Please check your connection settings"),
        ),
        Failed(problem) => (Error, problem.to_string()),
        ResolutionGot { width, height } => (Debug, format!("Got Resolution: {width} × {height}")),
        Connected => (Info, "Connected".into()),
        Disconnect => (Warn, "Disconnected".into()),
        ResolutionChanged => return None,
        Reconnecting { times } => (Warn, format!("Reconnect {times} times")),
        Reconnected => (Info, "ReconnectSuccess".into()),
        ScreencapFailed => (Error, "ScreencapFailed".into()),
        FastestWayToScreencap { method, cost } => {
            (Info, format!("FastestWayToScreencap {method} {cost}"))
        }
        ScreencapCost { avg, min, max } => (Debug, format!("ScreencapCost {avg} ({min} ~ {max})")),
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
    use maa_run_types::{CoreEvent::*, StageDrop, TaskType};

    use super::*;

    #[test]
    fn user_messages() {
        use Level::*;

        let offline = |during_login, after_battle| GameOffline {
            during_login,
            after_battle,
        };
        for (message, level, text) in [
            (TaskStarted(TaskType::Fight), Info, "Fight Start"),
            (TaskStopped(TaskType::Fight), Warn, "Fight Stopped"),
            (TaskFailed(TaskType::Fight), Error, "Fight Error"),
            (offline(false, false), Warn, "GameOffline"),
            (offline(false, true), Warn, "GameOffline after battle"),
            (Connection(ConnectionEvent::UuidGot), Debug, "Got UUID"),
            (
                Connection(ConnectionEvent::Disconnect),
                Warn,
                "Disconnected",
            ),
            (
                Connection(ConnectionEvent::ResolutionGot {
                    width: 1920,
                    height: 1080,
                }),
                Debug,
                "Got Resolution: 1920 × 1080",
            ),
            (
                Connection(ConnectionEvent::Failed(
                    ConnectionFailure::UnsupportedResolution {
                        reason: Some("Not 16:9".into()),
                        size: Some((1920, 1200)),
                    },
                )),
                Error,
                "UnsupportedResolution: Not 16:9 (1920 × 1200)",
            ),
            (
                AccountSwitched("1**4".into()),
                Info,
                "Switched to account 1**4",
            ),
            (BattleStarted, Info, "Mission started"),
            (
                MedicineUsed {
                    count: 2,
                    expiring: true,
                },
                Info,
                "Use 2 expiring medicine",
            ),
            (
                StageDrops {
                    stage: None,
                    drops: vec![StageDrop {
                        id: None,
                        name: "LMD".into(),
                        quantity: 240,
                    }],
                },
                Info,
                "Drops: LMD × 240",
            ),
            (
                StageDrops {
                    stage: None,
                    drops: vec![],
                },
                Info,
                "Drops: none",
            ),
            (
                RecruitResult {
                    level: 4,
                    tags: vec!["Healing".into(), "Support".into()],
                },
                Info,
                "RecruitResult: ★★★★ Healing, Support",
            ),
            (
                Settlement { exp: Some(100) },
                Info,
                "Gain 100 exp during this exploration",
            ),
            (
                Formation(vec!["A".into(), "B".into()]),
                Info,
                "BattleFormation A, B",
            ),
            (SssPassed, Info, "SSSGamePass"),
        ] {
            assert_eq!(
                describe(&message),
                Some((level, text.to_owned())),
                "{message:?}"
            );
        }
        assert_eq!(describe(&offline(true, false)), None);
        assert_eq!(describe(&offline(true, true)), None);
        assert_eq!(describe(&BattleSeries(2)), None);
        let kind = maa_run_types::MessageKind::SubTaskExtraInfo;
        assert_eq!(describe(&Unknown(kind)), None);
        assert_eq!(describe(&Malformed(kind)), None);
    }
}
