//! The messages of MaaCore as log entries.

use log::{Level, log, trace};
use maa_executor::Facility;
use maa_types::MessageKind;
use maa_worker::CoreMessage;
use serde::Deserialize;
use serde_json::Value;

/// Logs the raw message at trace level and its meaning for the user when known.
pub fn log(message: &CoreMessage, task_name: Option<&str>) {
    let kind = message.kind;
    let content = message.details.get();
    trace!("{kind:?}: {content}");
    if let Ok(content) = serde_json::from_str(content)
        && let Some((level, text)) = describe(kind, &content, task_name)
    {
        log!(level, "{text}");
    }
}

/// Returns the level and the text of the log entry for a message.
///
/// Returns `None` if the message is irrelevant to the user, unknown or incomplete.
fn describe(
    kind: MessageKind,
    message: &Value,
    task_name: Option<&str>,
) -> Option<(Level, String)> {
    use Level::*;
    use MessageKind::*;

    let name = || task_name.or_else(|| message["taskchain"].as_str());
    Some(match kind {
        InitFailed => (Error, "MaaCore failed to initialize".into()),
        ConnectionInfo => return describe_connection(message),
        AllTasksCompleted => (Debug, "MaaCore has finished all tasks".into()),
        Destroyed => (Debug, "MaaCore was unloaded".into()),
        TaskChainStart => (Info, format!("{} started", name()?)),
        TaskChainCompleted => (Info, format!("{} completed", name()?)),
        TaskChainStopped => (Warn, format!("{} stopped", name()?)),
        TaskChainError => (Error, format!("{} failed", name()?)),
        SubTaskError => return describe_error(message),
        SubTaskStart if message["subtask"] == "ProcessTask" => {
            // StartUp confirms the reconnect prompt as part of logging in.
            if message["taskchain"] == "StartUp" && message["details"]["task"] == "OfflineConfirm" {
                return None;
            }
            return describe_step(&message["details"]);
        }
        SubTaskExtraInfo => match message["taskchain"].as_str()? {
            name @ ("Depot" | "OperBox") => {
                if message["details"]["done"] != true {
                    return None;
                }
                (Info, format!("{name}: {message:#}"))
            }
            _ => return describe_info(message),
        },
        _ => return None,
    })
}

fn describe_connection(message: &Value) -> Option<(Level, String)> {
    use Level::*;

    let details = &message["details"];
    let number = |key| details[key].as_i64();
    let reason = |mut text: String| {
        if let Some(why) = message["why"].as_str().filter(|s| !s.is_empty()) {
            text.push_str(": ");
            text.push_str(why);
        }
        (Error, text)
    };
    Some(match message["what"].as_str()? {
        "UuidGot" => (Debug, format!("Device UUID: {}", details["uuid"].as_str()?)),
        "ConnectFailed" => {
            let address = details["address"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("the device");
            reason(format!("Failed to connect to {address}"))
        }
        "ResolutionGot" => {
            let (width, height) = (number("width")?, number("height")?);
            (Debug, format!("Resolution: {width} × {height}"))
        }
        "UnsupportedResolution" => reason("The resolution of the device is not supported".into()),
        "ResolutionError" => (Error, "Failed to get the resolution of the device".into()),
        "Connected" => (Info, "Connected to the device".into()),
        "Disconnect" => (Warn, "Lost the connection to the device".into()),
        "Reconnecting" => (
            Warn,
            format!(
                "Reconnecting to the device, attempt {}",
                number("times")?.checked_add(1)?
            ),
        ),
        "Reconnected" => (Info, "Reconnected to the device".into()),
        "ScreencapFailed" => (Error, "Failed to take a screenshot".into()),
        "FastestWayToScreencap" => {
            let (method, cost) = (details["method"].as_str()?, number("cost")?);
            (
                Debug,
                format!("Fastest screenshot method: {method} ({cost} ms)"),
            )
        }
        "ScreencapCost" => {
            let (avg, min, max) = (number("avg")?, number("min")?, number("max")?);
            (
                Debug,
                format!("Screenshots take {avg} ms on average ({min} – {max} ms)"),
            )
        }
        "TouchModeNotAvailable" => (
            Error,
            "The touch mode is not available on this device".into(),
        ),
        _ => return None,
    })
}

fn describe_error(message: &Value) -> Option<(Level, String)> {
    let why = || message["why"].as_str().filter(|s| !s.is_empty());
    let text = match message["subtask"].as_str()? {
        "StartGameTask" => "Failed to start the game".into(),
        "AutoRecruitTask" => format!("Recruitment: {}", why()?),
        "RecognizeDrops" => "Failed to recognize the drops".into(),
        "ReportToPenguinStats" => format!(
            "The drops were not reported to Penguin Statistics: {}",
            why()?
        ),
        "CheckStageValid" => "The stage has no drops".into(),
        _ => return None,
    };
    Some((Level::Warn, text))
}

/// Describes the start of a step in the `tasks.json` of MaaCore.
fn describe_step(details: &Value) -> Option<(Level, String)> {
    use Level::*;

    let times = || details["exec_times"].as_i64();
    Some(match details["task"].as_str()? {
        "StartButton2" | "AnnihilationConfirm" | "BattleStartAll" => {
            (Info, "Battle started".into())
        }
        "StoneConfirm" => (Info, format!("Using Originium ({} so far)", times()?)),
        "AbandonAction" => (Warn, "Auto deploy failed, the battle is abandoned".into()),
        "RecruitRefreshConfirm" => (Info, "Refreshing the tags".into()),
        "RecruitConfirm" => (Info, "Recruiting".into()),
        "InfrastDormDoubleConfirmButton" => {
            (Warn, "Transferring an operator from another room".into())
        }
        "StartExplore" => (Info, format!("Exploration {} started", times()?)),
        "ExitThenAbandon" => (Info, "Exploration abandoned".into()),
        "ExitThenConfirm" => (Info, "Exploration finished".into()),
        "MissionCompletedFlag" => (Info, "Battle won".into()),
        "MissionFailedFlag" => (Info, "Battle lost".into()),
        "StageTraderEnter" => (Info, "Entering a trader".into()),
        "StageSafeHouseEnter" => (Info, "Entering a safe house".into()),
        "StageCombatOpsEnter" | "StageCombatDpsEnter" => (Info, "Entering a combat".into()),
        "StageEmergencyOps" | "StageEmergencyDps" => (Info, "Entering an emergency combat".into()),
        "StageDreadfulFoe" | "StageDreadfulFoe-5Enter" => (Info, "Entering the boss combat".into()),
        "StageTraderInvestSystemFull" => (Warn, "The investment has reached its limit".into()),
        "GamePass" => (Info, "Exploration completed".into()),
        "OfflineConfirm" | "OfflineConfirmAfterBattle" => (Warn, "The game is offline".into()),
        "StageTraderSpecialShoppingAfterRefresh" => (Info, "Bought the special item".into()),
        _ => return None,
    })
}

fn describe_info(message: &Value) -> Option<(Level, String)> {
    use Level::*;

    let what = message["what"].as_str()?;
    let details = &message["details"];

    let text = |key| details[key].as_str();
    let number = |key| details[key].as_i64();
    let names = |key| {
        let names = details[key].as_array()?.iter().filter_map(Value::as_str);
        Some(join(names.map(str::to_owned).collect()))
    };
    Some(match what {
        // StartUp
        "AccountSwitch" => (
            Info,
            format!("Switched to account {}", text("account_name")?),
        ),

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
            (Info, format!("Sanity: {current}/{max}"))
        }
        "UseMedicine" => {
            let count = number("count")?;
            let expiring = if details["is_expiring"].as_bool()? {
                "expiring "
            } else {
                ""
            };
            (Info, format!("Using {expiring}sanity potions × {count}"))
        }

        // Infrast
        "EnterFacility" => {
            let facility = Facility::deserialize(&details["facility"]).ok()?;
            let index = u32::try_from(number("index")?).ok()?;
            (Info, format!("Entering {}", facility.room_name(index)))
        }
        "ProductIncorrect" => (Warn, "The product differs from the plan".into()),
        "ProductUnknown" => (Warn, "Failed to recognize the product".into()),
        "ProductChanged" => (Info, "Changed the product".into()),
        "NotEnoughStaff" => (Warn, "Not enough operators are available".into()),
        "ProductOfFacility" => (Info, format!("Product: {}", text("product")?)),
        "CustomInfrastRoomOperators" => {
            let names = names("names")?;
            (Info, format!("Operators: {names}"))
        }

        // Recruit
        "RecruitSpecialTag" | "RecruitRobotTag" => (Info, format!("Special tag: {}", text("tag")?)),
        "RecruitResult" => {
            let stars = "★".repeat(details["level"].as_u64()? as usize);
            (Info, format!("Tags: {stars} {}", names("tags")?))
        }
        "RecruitTagsSelected" => (Info, format!("Selected tags: {}", names("tags")?)),
        "RecruitTagsRefreshed" => {
            let count = number("count")?;
            (Info, format!("Refreshed the tags, {count} so far"))
        }

        // Roguelike
        "StageInfo" => (Info, format!("Combat: {}", text("name")?)),
        "StageInfoError" => (Warn, "Failed to recognize the stage".into()),
        "RoguelikeInvestment" => {
            let (count, total) = (number("count")?, number("total")?);
            let mut text = format!("Invested originium ingots × {count}, {total} in this task");
            if let Some(deposit) = number("deposit").filter(|&n| n >= 0) {
                text.push_str(&format!(", balance: {deposit}"));
            }
            (Info, text)
        }
        "RoguelikeSettlement" => {
            let exp = number("exp").or_else(|| text("exp")?.trim().parse().ok())?;
            (Info, format!("The exploration gave {exp} exp"))
        }

        // Copilot
        "BattleFormation" => (Info, format!("Formation: {}", names("formation")?)),
        "BattleFormationSelected" => {
            let selected = text("selected")?;
            (Info, format!("Selected {selected}"))
        }
        "CopilotAction" => {
            let action = text("action")?;
            match text("target").filter(|s| !s.is_empty()) {
                Some(target) => (Info, format!("{action} {target}")),
                None => (Info, action.to_owned()),
            }
        }

        // SSSCopilot
        "SSSStage" => (Info, format!("Stage: {}", text("stage")?)),
        "SSSSettlement" => {
            let why = message["why"]
                .as_str()
                .or_else(|| text("why"))?
                .trim_end_matches('.');
            (Info, format!("Settlement: {why}"))
        }
        "SSSGamePass" => (Info, "Completed all stages".into()),
        "UnsupportedLevel" => (Error, "The stage is not supported".into()),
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
    use MessageKind::*;
    use serde_json::json;

    use super::*;

    #[test]
    fn task_name_takes_precedence_over_the_chain() {
        let message = json!({"taskchain": "Fight"});
        assert_eq!(
            describe(TaskChainStart, &message, Some("Farm rocks")),
            Some((Level::Info, "Farm rocks started".into()))
        );
        assert_eq!(
            describe(TaskChainError, &message, None),
            Some((Level::Error, "Fight failed".into()))
        );
    }

    #[test]
    fn connection() {
        let connection = |message| describe(ConnectionInfo, &message, None);
        assert_eq!(
            connection(json!({"what":"ConnectFailed"})),
            Some((Level::Error, "Failed to connect to the device".into()))
        );
        let retry = json!({"what":"Reconnecting","details":{"times":0}});
        assert_eq!(
            connection(retry),
            Some((Level::Warn, "Reconnecting to the device, attempt 1".into()))
        );
    }

    #[test]
    fn offline_prompt() {
        let step = |chain: &str, task: &str| {
            let message =
                json!({"taskchain":chain,"subtask":"ProcessTask","details":{"task":task}});
            describe(SubTaskStart, &message, None).map(|(level, _)| level)
        };
        assert_eq!(step("StartUp", "OfflineConfirm"), None);
        assert_eq!(step("Fight", "OfflineConfirm"), Some(Level::Warn));
        let after_battle = step("Fight", "OfflineConfirmAfterBattle");
        assert_eq!(after_battle, Some(Level::Warn));
    }

    #[test]
    fn extra_info() {
        let info = |what: &str, details: Value| {
            let message = json!({"what":what,"details":details});
            describe_info(&message).map(|(_, text)| text)
        };
        let drops =
            json!({"drops":[{"itemName":"LMD","quantity":240},{"itemName":"A","quantity":1}]});
        assert_eq!(
            info("StageDrops", drops).as_deref(),
            Some("Drops: LMD × 240, A × 1")
        );
        let medicine = json!({"count":1,"is_expiring":true});
        assert_eq!(
            info("UseMedicine", medicine).as_deref(),
            Some("Using expiring sanity potions × 1")
        );
        let mut investment = json!({"count":1,"total":3});
        let invested = info("RoguelikeInvestment", investment.clone());
        assert!(invested.is_some_and(|text| !text.contains("balance")));
        investment["deposit"] = (-1).into();
        assert!(info("RoguelikeInvestment", investment).is_some_and(|s| !s.contains("balance")));
        let settlement = info("RoguelikeSettlement", json!({"exp":" 42 "}));
        assert_eq!(settlement, info("RoguelikeSettlement", json!({"exp":42})));
        assert!(settlement.is_some());
        let action = info("CopilotAction", json!({"action":"SpeedUp"}));
        assert_eq!(action.as_deref(), Some("SpeedUp"));
        let message = json!({"what":"SSSSettlement","why":"Finished."});
        assert_eq!(
            describe_info(&message),
            Some((Level::Info, "Settlement: Finished".into()))
        );
    }

    #[test]
    fn only_show_final_results() {
        for name in ["Depot", "OperBox"] {
            let mut message = json!({"taskchain":name, "details":{"done":false}});
            assert_eq!(describe(SubTaskExtraInfo, &message, None), None);
            message["details"]["done"] = true.into();
            assert!(describe(SubTaskExtraInfo, &message, None).is_some());
        }
    }

    #[test]
    fn irrelevant_or_incomplete_messages() {
        assert_eq!(describe(AsyncCallInfo, &json!({}), None), None);
        assert_eq!(describe(TaskChainStart, &json!({}), None), None);
        let incomplete = json!({"what":"StageDrops","details":{"drops":[{}]}});
        assert_eq!(describe_info(&incomplete), None);
    }
}
