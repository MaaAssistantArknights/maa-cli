//! Display local and subscribed MaaCore events in the same way.

use log::{Level, log, trace};
use maa_run_types::callback::{
    ConnectionInfo, Event, EventKind, ExtraInfo, Failure, Resolution, Step, SubTask, SubTaskError,
    TaskChainAction, TaskChainInfo,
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

    let why = event.why.as_deref().filter(|why| !why.is_empty());
    Some(match &event.kind {
        InternalError => (Error, "MaaCore internal error".into()),
        InitFailed { what } => (Error, match why.or(what.as_deref()) {
            Some(reason) => format!("InitializationError: {reason}"),
            None => "InitializationError".into(),
        }),
        ConnectionInfo(info) => return describe_connection(info, why),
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
        Step(step) => return describe_step(step),
        SubTaskError(error) => return describe_failure(error, why),
        SubTaskExtraInfo(info) => return describe_extra(info, why),
        _ => return None,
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

fn describe_step(step: &Step) -> Option<(Level, String)> {
    use Level::*;
    use Step::*;

    let (level, text) = match step {
        OfflinePrompt => (Warn, "Game offline"),
        OfflinePromptAfterBattle => (Warn, "Game offline after battle"),
        BattleStarted => (Info, "Mission started"),
        StoneUsed => (Info, "Used one Originium"),
        AutoDeployFailed => (Warn, "Auto deploy failed"),
        TagsRefreshed => (Info, "Refresh Tags"),
        Recruited => (Info, "Recruit"),
        DormAssignmentConfirmed => (Warn, "Dormitory assignment confirmed"),
        ExplorationStarted => (Info, "Start exploration"),
        ExplorationAbandoned => (Info, "Exploration abandoned"),
        ExplorationExited => (Info, "Exploration ended"),
        ExplorationPassed => (Info, "Exploration passed"),
        MissionCompleted => (Info, "Mission completed"),
        MissionFailed => (Info, "Mission failed"),
        TraderEntered => (Info, "Entered trader"),
        SafeHouseEntered => (Info, "Entered safe house"),
        CombatEntered => (Info, "Entered combat"),
        EmergencyEntered => (Info, "Entered emergency operation"),
        BossEntered => (Info, "Entered boss stage"),
        InvestmentFull => (Warn, "Investment limit reached"),
        SpecialItemBought => (Info, "Special item purchased"),
        MissionStarted => (Info, "Mission started"),
        BattleSettled | AbandonmentConfirmed | ExplorationFailed | Unknown(_) => return None,
    };
    Some((level, text.into()))
}

fn describe_extra(info: &ExtraInfo, why: Option<&str>) -> Option<(Level, String)> {
    use ExtraInfo::*;
    use Level::*;

    Some(match info {
        AccountSwitch { account_name } => (Info, format!("Switched to account {account_name}")),
        UseMedicine {
            count, is_expiring, ..
        } => {
            let kind = if *is_expiring {
                "expiring medicine"
            } else {
                "medicine"
            };
            (Info, format!("Use {count} {kind}"))
        }
        SanityBeforeStage {
            current_sanity: Some(current),
            max_sanity: Some(max),
            ..
        } => (Info, format!("Current sanity: {current}/{max}")),
        StageDrops { drops, .. } => {
            let items: Vec<_> = drops
                .iter()
                .map(|item| format!("{} × {}", item.item_name, item.quantity))
                .collect();
            (Info, format!("Drops: {}", join(&items)))
        }
        RecruitSpecialTag { tag, .. } => (Info, format!("RecruitingTips: {tag}")),
        RecruitResult { level, tags, .. } => {
            let stars = "★".repeat(*level as usize);
            (Info, format!("RecruitResult: {stars} {}", join(tags)))
        }
        RecruitTagsSelected { tags } => (Info, format!("RecruitTagsSelected: {}", join(tags))),
        RecruitTagsRefreshed { count, .. } => {
            (Info, format!("RecruitTagsRefreshed: {count} times"))
        }
        EnterFacility(room) => (
            Info,
            format!("EnterFacility {} #{}", room.facility, room.index),
        ),
        ProductIncorrect { .. } => (Warn, "ProductIncorrect".into()),
        ProductChanged { .. } => (Info, "ProductChanged".into()),
        NotEnoughStaff(_) => (Error, "NotEnoughStaff".into()),
        ProductOfFacility { product, .. } => (Info, format!("ProductOfFacility: {product}")),
        CustomInfrastRoomOperators { names, .. } => {
            (Info, format!("CustomInfrastRoomOperators: {}", join(names)))
        }
        StageInfo { name, .. } => (Info, format!("StartCombat {name}")),
        StageInfoError => (Error, "StageInfoError".into()),
        RoguelikeInvestment {
            count,
            total,
            deposit,
        } => (
            Info,
            format!("Deposit {count} / {total} / {deposit} originium ingots"),
        ),
        RoguelikeSettlement(settlement) => {
            let exp = settlement.exp?;
            (Info, format!("Gain {exp} exp during this exploration"))
        }
        BattleFormation { formation } => (Info, format!("BattleFormation {}", join(formation))),
        BattleFormationSelected { selected, .. } => {
            (Info, format!("BattleFormationSelected {selected}"))
        }
        CopilotAction { action, target, .. } => (Info, format!("CurrentSteps {action} {target}")),
        SssStage { stage } => (Info, format!("CurrentStage {stage}")),
        SssSettlement(details) => {
            let reason = details.as_ref().and_then(|d| d.why.as_deref()).or(why)?;
            (Info, format!("SSSSettlement {reason}"))
        }
        SssGamePass => (Info, "SSSGamePass".into()),
        UnsupportedLevel { .. } => (Error, "UnsupportedLevel".into()),
        DepotInfo(result) => (
            Info,
            format!("Depot: {}", serde_json::to_string_pretty(result).ok()?),
        ),
        OperBoxInfo(result) => (
            Info,
            format!("OperBox: {} operators", result.own_opers.len()),
        ),
        ExceededLimit {
            task,
            exec_times,
            max_times,
        } => (
            Debug,
            format!("{task} reached its execution limit ({exec_times}/{max_times})"),
        ),
        _ => return None,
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
    use log::Level::*;
    use maa_run_types::callback::{DropItem, ErrorDetails, MessageKind};

    use super::*;

    #[track_caller]
    fn check(event: &Event, level: Level, text: &str) {
        assert_eq!(describe(event), Some((level, text.to_owned())), "{event:?}");
    }

    fn with_reason(kind: EventKind, why: &str) -> Event {
        Event {
            why: Some(why.into()),
            ..Event::new(kind)
        }
    }

    #[test]
    fn task_messages() {
        use EventKind::{InternalError, TaskChainExtraInfo};

        check(&Event::new(InternalError), Error, "MaaCore internal error");

        let route = TaskChainExtraInfo(TaskChainInfo {
            what: Some(TaskChainAction::RoutingRestart),
            node_cost: Some(30),
        });
        check(
            &with_reason(route, "TooManyBattlesAhead"),
            Info,
            "Restarting exploration: too many battles ahead (node cost 30)",
        );

        let failure = EventKind::SubTaskError(SubTaskError {
            what: Some(Failure::UnknownTask),
            details: Some(ErrorDetails {
                tasks: Some(vec!["Fight@Node".into()]),
            }),
            subtask: None,
        });
        check(
            &Event::new(failure),
            Error,
            "Unknown tasks in resources: Fight@Node",
        );
    }

    #[test]
    fn step_messages() {
        let step = |step| Event::new(EventKind::Step(step));
        check(&step(Step::BattleStarted), Info, "Mission started");
        check(&step(Step::OfflinePrompt), Warn, "Game offline");
        check(
            &step(Step::OfflinePromptAfterBattle),
            Warn,
            "Game offline after battle",
        );
        assert_eq!(describe(&Event::new(EventKind::TaskChainCompleted)), None);
    }

    #[test]
    fn connection_messages() {
        use ConnectionInfo::*;

        let connection = |info| Event::new(EventKind::ConnectionInfo(info));
        check(&connection(UuidGot), Debug, "Got UUID");
        check(&connection(Disconnect), Warn, "Disconnected");
        let screen = ResolutionGot {
            width: 1920,
            height: 1080,
        };
        check(&connection(screen), Debug, "Got Resolution: 1920 × 1080");

        let error = EventKind::ConnectionInfo(ConnectFailed);
        check(
            &with_reason(error, "Device busy"),
            Error,
            "ConnectFailed: Device busy. Please check your connection settings",
        );
    }

    #[test]
    fn extra_messages() {
        use ExtraInfo::*;

        let show = |info, text| check(&Event::new(EventKind::SubTaskExtraInfo(info)), Info, text);
        show(OperBoxInfo(Default::default()), "OperBox: 0 operators");
        let account_name = "1234".into();
        show(AccountSwitch { account_name }, "Switched to account 1234");
        show(
            UseMedicine {
                count: 2,
                is_expiring: true,
                medicines: vec![],
            },
            "Use 2 expiring medicine",
        );
        let item = DropItem {
            item_id: "4001".into(),
            drop_type: "NORMAL_DROP".into(),
            item_name: "LMD".into(),
            quantity: 240,
        };
        let drops = |drops| StageDrops {
            stage: Box::new(maa_run_types::callback::Stage {
                code: "1-7".into(),
                id: None,
            }),
            stars: 3,
            cur_times: None,
            annihilation_weekly_process: None,
            stats: vec![],
            drops,
        };
        show(drops(vec![item]), "Drops: LMD × 240");
        show(drops(vec![]), "Drops: none");
        let tags = vec!["Healing".into(), "Support".into()];
        show(
            RecruitResult {
                level: 4,
                tags,
                result: vec![],
            },
            "RecruitResult: ★★★★ Healing, Support",
        );
        show(
            RoguelikeSettlement(Box::new(maa_run_types::callback::Settlement {
                exp: Some(100),
                ..Default::default()
            })),
            "Gain 100 exp during this exploration",
        );
        let formation = vec!["A".into(), "B".into()];
        show(BattleFormation { formation }, "BattleFormation A, B");
        show(SssGamePass, "SSSGamePass");
        let settlement = EventKind::SubTaskExtraInfo(SssSettlement(None));
        check(&with_reason(settlement, "done"), Info, "SSSSettlement done");

        let sanity = |current_sanity, max_sanity| SanityBeforeStage {
            report_time: "2026-12-28 00:00:00.000".into(),
            current_sanity,
            max_sanity,
        };
        show(sanity(Some(42), Some(135)), "Current sanity: 42/135");
        let kind = MessageKind::SubTaskExtraInfo;
        for event in [
            EventKind::SubTaskExtraInfo(sanity(None, None)),
            EventKind::SubTaskExtraInfo(FightTimes {
                times_finished: Some(2),
                finished: Some(true),
                series: None,
                sanity_cost: None,
            }),
            EventKind::Unknown {
                kind,
                what: Some("NewTag".into()),
            },
            EventKind::Malformed(kind),
        ] {
            assert_eq!(describe(&Event::new(event)), None);
        }
    }
}
