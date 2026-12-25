//! The messages of MaaCore as log entries.

use log::{Level, log, trace};
use maa_config::mask;
use maa_types::MessageKind;
use maa_worker::CoreMessage;
use serde_json::Value;

/// Logs what a message means for the user.
///
/// Any other message is only logged as it is, which helps to investigate problems.
pub fn log(message: &CoreMessage) {
    let kind = message.kind;
    let content = message.details.get();
    let content = serde_json::from_str(content).unwrap_or_else(|_| content.into());
    match describe(kind, &content) {
        Some((level, text)) => log!(level, "{text}"),
        None => trace!("{kind:?}: {content:#}"),
    }
}

/// Returns the level and the text of the log entry for a message.
///
/// Returns `None` if the message is irrelevant to the user, unknown or incomplete.
fn describe(kind: MessageKind, message: &Value) -> Option<(Level, String)> {
    use Level::*;
    use MessageKind::*;

    let task = || message["taskchain"].as_str();
    Some(match kind {
        InitFailed => (Error, "InitializationError".into()),
        ConnectionInfo => return describe_connection(message),
        AllTasksCompleted => (Info, "AllTasksCompleted".into()),
        Destroyed => (Debug, "Instance destroyed".into()),
        TaskChainStart => (Info, format!("{} Start", task()?)),
        TaskChainCompleted => (Info, format!("{} Completed", task()?)),
        TaskChainStopped => (Warn, format!("{} Stopped", task()?)),
        TaskChainError => (Error, format!("{} Error", task()?)),
        SubTaskError => return describe_error(message),
        SubTaskStart if message["subtask"] == "ProcessTask" => {
            return describe_step(&message["details"]);
        }
        SubTaskExtraInfo => match task()? {
            name @ ("Depot" | "OperBox") => (Info, format!("{name}: {message:#}")),
            _ => return describe_info(message["what"].as_str()?, &message["details"]),
        },
        _ => return None,
    })
}

fn describe_connection(message: &Value) -> Option<(Level, String)> {
    use Level::*;

    let details = &message["details"];
    let number = |key| details[key].as_i64();
    Some(match message["what"].as_str()? {
        "UuidGot" => (Debug, format!("Got UUID: {}", details["uuid"].as_str()?)),
        "ConnectFailed" => {
            let why = message["why"].as_str()?;
            let text = format!(
                "Failed to connect to android device, {why}, Please check your connect \
                 configuration: {details:#}"
            );
            (Error, text)
        }
        "ResolutionGot" => {
            let (width, height) = (number("width")?, number("height")?);
            (Debug, format!("Got Resolution: {width} × {height}"))
        }
        "UnsupportedResolution" => (Error, "UnsupportedResolution".into()),
        "ResolutionError" => (Error, "ResolutionAcquisitionFailure".into()),
        "Connected" => (Info, "Connected".into()),
        "Disconnect" => (Warn, "Disconnected".into()),
        "Reconnecting" => (Warn, format!("Reconnect {} times", number("times")?)),
        "Reconnected" => (Info, "ReconnectSuccess".into()),
        "ScreencapFailed" => (Error, "ScreencapFailed".into()),
        "FastestWayToScreencap" => {
            let (method, cost) = (details["method"].as_str()?, number("cost")?);
            (Info, format!("FastestWayToScreencap {method} {cost}"))
        }
        "ScreencapCost" => {
            let (avg, min, max) = (number("avg")?, number("min")?, number("max")?);
            (Debug, format!("ScreencapCost {avg} ({min} ~ {max})"))
        }
        "TouchModeNotAvailable" => (Error, "TouchModeNotAvailable".into()),
        _ => return None,
    })
}

fn describe_error(message: &Value) -> Option<(Level, String)> {
    let why = || message["why"].as_str();
    let text = match message["subtask"].as_str()? {
        "StartGameTask" => "FailedToStartGame".into(),
        "AutoRecruitTask" => format!("{} HasReturned", why()?),
        "RecognizeDrops" => "FailedToRecognizeDrops".into(),
        "ReportToPenguinStats" => format!("FailedToReportToPenguinStats, {}", why()?),
        "CheckStageValid" => "TheEX".into(),
        _ => return None,
    };
    Some((Level::Error, text))
}

/// Describes the start of a step in the `tasks.json` of MaaCore.
fn describe_step(details: &Value) -> Option<(Level, String)> {
    use Level::*;

    let times = || details["exec_times"].as_i64();
    Some(match details["task"].as_str()? {
        "StartButton2" | "AnnihilationConfirm" => (Info, "Mission started".into()),
        "StoneConfirm" => (Info, format!("Use {} stones", times()?)),
        "AbandonAction" => (Warn, "PRTS error".into()),
        "RecruitRefreshConfirm" => (Info, "Refresh Tags".into()),
        "RecruitConfirm" => (Info, "Recruit".into()),
        "InfrastDormDoubleConfirmButton" => (Warn, "InfrastDormDoubleConfirmed".into()),
        "StartExplore" => (Info, format!("Start exploration {} times", times()?)),
        "ExitThenAbandon" => (Info, "Exploration Abandoned".into()),
        "ExitThenConfirm" => (Info, "ExplorationConfirmed".into()),
        "MissionCompletedFlag" => (Info, "MissionCompleted".into()),
        "MissionFailedFlag" => (Info, "MissionFailed".into()),
        "StageTraderEnter" => (Info, "StageTraderEnter".into()),
        "StageSafeHouseEnter" => (Info, "StageSafeHouseEnter".into()),
        "StageCombatOpsEnter" | "StageCombatDpsEnter" => (Info, "StageCombatOpsEnter".into()),
        "StageEmergencyOps" | "StageEmergencyDps" => (Info, "EmergencyOpsEnter".into()),
        "StageDreadfulFoe" | "StageDreadfulFoe-5Enter" => (Info, "DreadfulFoe".into()),
        "StageTraderInvestSystemFull" => (Warn, "TraderInvestSystemFull".into()),
        "GamePass" => (Info, "RoguelikeGamePass".into()),
        "OfflineConfirm" => (Warn, "GameOffline".into()),
        "BattleStartAll" => (Info, "MissionStart".into()),
        "StageTraderSpecialShoppingAfterRefresh" => (Info, "RoguelikeSpecialItemBought".into()),
        _ => return None,
    })
}

fn describe_info(what: &str, details: &Value) -> Option<(Level, String)> {
    use Level::*;

    let text = |key| details[key].as_str();
    let number = |key| details[key].as_i64();
    let names = |key| {
        let names = details[key].as_array()?.iter().filter_map(Value::as_str);
        Some(join(names.map(str::to_owned).collect()))
    };
    Some(match what {
        // StartUp
        "AccountSwitch" => {
            let account = mask(text("account_name")?);
            (Info, format!("Switched to account {account}"))
        }

        // Fight
        "StageDrops" => {
            let drops = details["drops"].as_array()?.iter().map(|drop| {
                let (item, count) = (drop["itemName"].as_str()?, drop["quantity"].as_i64()?);
                Some(format!("{item} × {count}"))
            });
            (
                Info,
                format!("Drops: {}", join(drops.collect::<Option<_>>()?)),
            )
        }
        "SanityBeforeStage" => {
            let (current, max) = (number("current_sanity")?, number("max_sanity")?);
            (Info, format!("Current sanity: {current}/{max}"))
        }
        "UseMedicine" => {
            let count = number("count")?;
            let kind = if details["is_expiring"].as_bool()? {
                "expiring medicine"
            } else {
                "medicine"
            };
            (Info, format!("Use {count} {kind}"))
        }

        // Infrast
        "EnterFacility" => {
            let (facility, index) = (text("facility")?, number("index")?);
            (Info, format!("EnterFacility {facility} #{index}"))
        }
        "ProductIncorrect" => (Warn, "ProductIncorrect".into()),
        "ProductUnknown" => (Error, "ProductUnknown".into()),
        "ProductChanged" => (Info, "ProductChanged".into()),
        "NotEnoughStaff" => (Error, "NotEnoughStaff".into()),
        "ProductOfFacility" => (Info, format!("ProductOfFacility: {}", text("product")?)),
        "CustomInfrastRoomOperators" => {
            let names = names("names")?;
            (Info, format!("CustomInfrastRoomOperators: {names}"))
        }

        // Recruit
        "RecruitSpecialTag" | "RecruitRobotTag" => {
            (Info, format!("RecruitingTips: {}", text("tag")?))
        }
        "RecruitResult" => {
            let stars = "★".repeat(details["level"].as_u64()? as usize);
            (Info, format!("RecruitResult: {stars} {}", names("tags")?))
        }
        "RecruitTagsSelected" => (Info, format!("RecruitTagsSelected: {}", names("tags")?)),
        "RecruitTagsRefreshed" => {
            let count = number("count")?;
            (Info, format!("RecruitTagsRefreshed: {count} times"))
        }

        // Roguelike
        "StageInfo" => (Info, format!("StartCombat {}", text("name")?)),
        "StageInfoError" => (Error, "StageInfoError".into()),
        "RoguelikeInvestment" => {
            let (count, total) = (number("count")?, number("total")?);
            let deposit = number("deposit")?;
            let text = format!("Deposit {count} / {total} / {deposit} originium ingots");
            (Info, text)
        }
        "RoguelikeSettlement" => {
            let exp = number("exp")?;
            (Info, format!("Gain {exp} exp during this exploration"))
        }

        // Copilot
        "BattleFormation" => (Info, format!("BattleFormation {}", names("formation")?)),
        "BattleFormationSelected" => {
            let selected = text("selected")?;
            (Info, format!("BattleFormationSelected {selected}"))
        }
        "CopilotAction" => {
            let (action, target) = (text("action")?, text("target")?);
            (Info, format!("CurrentSteps {action} {target}"))
        }

        // SSSCopilot
        "SSSStage" => (Info, format!("CurrentStage {}", text("stage")?)),
        "SSSSettlement" => (Info, format!("SSSSettlement {}", text("why")?)),
        "SSSGamePass" => (Info, "SSSGamePass".into()),
        "UnsupportedLevel" => (Error, "UnsupportedLevel".into()),
        _ => return None,
    })
}

fn join(names: Vec<String>) -> String {
    if names.is_empty() {
        "none".to_owned()
    } else {
        names.join(", ")
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use Level::*;
    use MessageKind::*;
    use serde_json::json;

    use super::*;

    #[track_caller]
    fn assert_describes(kind: MessageKind, message: &Value, level: Level, text: &str) {
        let expected = Some((level, text.to_owned()));
        assert_eq!(describe(kind, message), expected, "{kind:?}: {message}");
    }

    #[test]
    fn tasks() {
        let message = json!({"taskchain": "Fight", "taskid": 1});
        assert_describes(TaskChainStart, &message, Info, "Fight Start");
        assert_describes(TaskChainCompleted, &message, Info, "Fight Completed");
        assert_describes(TaskChainStopped, &message, Warn, "Fight Stopped");
        assert_describes(TaskChainError, &message, Error, "Fight Error");
        assert_describes(AllTasksCompleted, &message, Info, "AllTasksCompleted");
        assert_describes(InitFailed, &json!({}), Error, "InitializationError");
        assert_describes(Destroyed, &json!({}), Debug, "Instance destroyed");
    }

    #[test]
    fn connection() {
        for (what, details, level, text) in [
            ("UuidGot", json!({"uuid": "1234"}), Debug, "Got UUID: 1234"),
            (
                "ResolutionGot",
                json!({"width": 1920, "height": 1080}),
                Debug,
                "Got Resolution: 1920 × 1080",
            ),
            (
                "UnsupportedResolution",
                json!({}),
                Error,
                "UnsupportedResolution",
            ),
            (
                "ResolutionError",
                json!({}),
                Error,
                "ResolutionAcquisitionFailure",
            ),
            ("Connected", json!({}), Info, "Connected"),
            ("Disconnect", json!({}), Warn, "Disconnected"),
            (
                "Reconnecting",
                json!({"times": 3}),
                Warn,
                "Reconnect 3 times",
            ),
            ("Reconnected", json!({}), Info, "ReconnectSuccess"),
            ("ScreencapFailed", json!({}), Error, "ScreencapFailed"),
            (
                "FastestWayToScreencap",
                json!({"method": "RawByNc", "cost": 30}),
                Info,
                "FastestWayToScreencap RawByNc 30",
            ),
            (
                "ScreencapCost",
                json!({"avg": 30, "min": 20, "max": 40}),
                Debug,
                "ScreencapCost 30 (20 ~ 40)",
            ),
            (
                "TouchModeNotAvailable",
                json!({}),
                Error,
                "TouchModeNotAvailable",
            ),
        ] {
            let message = json!({"what": what, "why": "", "details": details});
            assert_describes(ConnectionInfo, &message, level, text);
        }

        let message = json!({
            "what": "ConnectFailed",
            "why": "ConfigNotFound",
            "details": {"address": "127.0.0.1:5555"},
        });
        let text = "Failed to connect to android device, ConfigNotFound, Please check your \
                    connect configuration: {\n  \"address\": \"127.0.0.1:5555\"\n}";
        assert_describes(ConnectionInfo, &message, Error, text);
    }

    #[test]
    fn errors() {
        for (subtask, text) in [
            ("StartGameTask", "FailedToStartGame"),
            ("AutoRecruitTask", "Timeout HasReturned"),
            ("RecognizeDrops", "FailedToRecognizeDrops"),
            (
                "ReportToPenguinStats",
                "FailedToReportToPenguinStats, Timeout",
            ),
            ("CheckStageValid", "TheEX"),
        ] {
            let message = json!({"subtask": subtask, "why": "Timeout"});
            assert_describes(SubTaskError, &message, Error, text);
        }
    }

    #[test]
    fn steps() {
        for (task, level, text) in [
            ("StartButton2", Info, "Mission started"),
            ("AnnihilationConfirm", Info, "Mission started"),
            ("StoneConfirm", Info, "Use 2 stones"),
            ("AbandonAction", Warn, "PRTS error"),
            ("RecruitRefreshConfirm", Info, "Refresh Tags"),
            ("RecruitConfirm", Info, "Recruit"),
            (
                "InfrastDormDoubleConfirmButton",
                Warn,
                "InfrastDormDoubleConfirmed",
            ),
            ("StartExplore", Info, "Start exploration 2 times"),
            ("ExitThenAbandon", Info, "Exploration Abandoned"),
            ("ExitThenConfirm", Info, "ExplorationConfirmed"),
            ("MissionCompletedFlag", Info, "MissionCompleted"),
            ("MissionFailedFlag", Info, "MissionFailed"),
            ("StageTraderEnter", Info, "StageTraderEnter"),
            ("StageSafeHouseEnter", Info, "StageSafeHouseEnter"),
            ("StageCombatOpsEnter", Info, "StageCombatOpsEnter"),
            ("StageCombatDpsEnter", Info, "StageCombatOpsEnter"),
            ("StageEmergencyOps", Info, "EmergencyOpsEnter"),
            ("StageEmergencyDps", Info, "EmergencyOpsEnter"),
            ("StageDreadfulFoe", Info, "DreadfulFoe"),
            ("StageDreadfulFoe-5Enter", Info, "DreadfulFoe"),
            (
                "StageTraderInvestSystemFull",
                Warn,
                "TraderInvestSystemFull",
            ),
            ("GamePass", Info, "RoguelikeGamePass"),
            ("OfflineConfirm", Warn, "GameOffline"),
            ("BattleStartAll", Info, "MissionStart"),
            (
                "StageTraderSpecialShoppingAfterRefresh",
                Info,
                "RoguelikeSpecialItemBought",
            ),
        ] {
            let message = json!({
                "taskchain": "Roguelike",
                "subtask": "ProcessTask",
                "details": {"task": task, "exec_times": 2},
            });
            assert_describes(SubTaskStart, &message, level, text);
        }
    }

    #[test]
    fn details() {
        for (what, details, level, text) in [
            (
                "AccountSwitch",
                json!({"account_name": "123****4567"}),
                Info,
                "Switched to account 1*********7",
            ),
            (
                "StageDrops",
                json!({"drops": [
                    {"itemName": "LMD", "quantity": 240},
                    {"itemName": "Device", "quantity": 1},
                ]}),
                Info,
                "Drops: LMD × 240, Device × 1",
            ),
            ("StageDrops", json!({"drops": []}), Info, "Drops: none"),
            (
                "SanityBeforeStage",
                json!({"current_sanity": 100, "max_sanity": 135}),
                Info,
                "Current sanity: 100/135",
            ),
            (
                "UseMedicine",
                json!({"count": 2, "is_expiring": false}),
                Info,
                "Use 2 medicine",
            ),
            (
                "UseMedicine",
                json!({"count": 2, "is_expiring": true}),
                Info,
                "Use 2 expiring medicine",
            ),
            (
                "EnterFacility",
                json!({"facility": "Mfg", "index": 1}),
                Info,
                "EnterFacility Mfg #1",
            ),
            ("ProductIncorrect", json!({}), Warn, "ProductIncorrect"),
            ("ProductUnknown", json!({}), Error, "ProductUnknown"),
            ("ProductChanged", json!({}), Info, "ProductChanged"),
            ("NotEnoughStaff", json!({}), Error, "NotEnoughStaff"),
            (
                "ProductOfFacility",
                json!({"facility": "Mfg", "index": 1, "product": "PureGold"}),
                Info,
                "ProductOfFacility: PureGold",
            ),
            (
                "CustomInfrastRoomOperators",
                json!({"facility": "Mfg", "index": 1, "names": ["A", "B"], "candidates": []}),
                Info,
                "CustomInfrastRoomOperators: A, B",
            ),
            (
                "RecruitSpecialTag",
                json!({"tag": "Senior Operator"}),
                Info,
                "RecruitingTips: Senior Operator",
            ),
            (
                "RecruitRobotTag",
                json!({"tag": "Robot"}),
                Info,
                "RecruitingTips: Robot",
            ),
            (
                "RecruitResult",
                json!({"level": 4, "tags": ["Healing", "Support"]}),
                Info,
                "RecruitResult: ★★★★ Healing, Support",
            ),
            (
                "RecruitTagsSelected",
                json!({"tags": []}),
                Info,
                "RecruitTagsSelected: none",
            ),
            (
                "RecruitTagsRefreshed",
                json!({"count": 1}),
                Info,
                "RecruitTagsRefreshed: 1 times",
            ),
            (
                "StageInfo",
                json!({"name": "Gun Emplacements"}),
                Info,
                "StartCombat Gun Emplacements",
            ),
            ("StageInfoError", json!({}), Error, "StageInfoError"),
            (
                "RoguelikeInvestment",
                json!({"count": 1, "total": 2, "deposit": 3}),
                Info,
                "Deposit 1 / 2 / 3 originium ingots",
            ),
            (
                "RoguelikeSettlement",
                json!({"exp": 100}),
                Info,
                "Gain 100 exp during this exploration",
            ),
            (
                "BattleFormation",
                json!({"formation": ["A", "B"]}),
                Info,
                "BattleFormation A, B",
            ),
            (
                "BattleFormationSelected",
                json!({"selected": "A"}),
                Info,
                "BattleFormationSelected A",
            ),
            (
                "CopilotAction",
                json!({"action": "Deploy", "target": "A"}),
                Info,
                "CurrentSteps Deploy A",
            ),
            (
                "SSSStage",
                json!({"stage": "LT-1"}),
                Info,
                "CurrentStage LT-1",
            ),
            (
                "SSSSettlement",
                json!({"why": "Finished"}),
                Info,
                "SSSSettlement Finished",
            ),
            ("SSSGamePass", json!({}), Info, "SSSGamePass"),
            ("UnsupportedLevel", json!({}), Error, "UnsupportedLevel"),
        ] {
            let message = json!({"taskchain": "Fight", "what": what, "details": details});
            assert_describes(SubTaskExtraInfo, &message, level, text);
        }

        let depot = json!({"taskchain": "Depot", "what": "DepotInfo"});
        let text = "Depot: {\n  \"taskchain\": \"Depot\",\n  \"what\": \"DepotInfo\"\n}";
        assert_describes(SubTaskExtraInfo, &depot, Info, text);
    }

    #[test]
    fn other_messages_are_not_described() {
        for (kind, message) in [
            (AsyncCallInfo, json!({"what": "Connect"})),
            (SubTaskCompleted, json!({"subtask": "ProcessTask"})),
            (TaskChainStart, json!({})),
            (ConnectionInfo, json!({"what": "New", "details": {}})),
            (
                ConnectionInfo,
                json!({"what": "Reconnecting", "details": {}}),
            ),
            (SubTaskError, json!({"subtask": "ProcessTask"})),
            (
                SubTaskStart,
                json!({"subtask": "ProcessTask", "details": {"task": "Return"}}),
            ),
            (
                SubTaskExtraInfo,
                json!({"taskchain": "Fight", "what": "FightTimes", "details": {"series": 1}}),
            ),
        ] {
            assert_eq!(describe(kind, &message), None, "{kind:?}: {message}");
        }
    }
}
