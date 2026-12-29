use std::{collections::BTreeMap, fmt};

use maa_callback::{Event, EventKind, ExtraInfo, StepName};
use maa_types::TaskType;
use serde::{Deserialize, Serialize};

use crate::{Facility, OwnedOperator, Room};

macro_rules! task_details {
    ($($kind:ident($detail:ident)),+; $($plain:ident),+ $(,)?) => {
        /// The kind of task and the results it has reported across all attempts.
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub enum TaskDetail {
            $($kind($detail),)+
            $($plain,)+
        }

        impl TaskDetail {
            /// Creates a task with no results yet.
            pub fn new(kind: TaskType) -> Self {
                match kind {
                    $(TaskType::$kind => Self::$kind($detail::default()),)+
                    $(TaskType::$plain => Self::$plain,)+
                }
            }

            /// Returns the task type.
            pub fn kind(&self) -> TaskType {
                match self {
                    $(Self::$kind(_) => TaskType::$kind,)+
                    $(Self::$plain => TaskType::$plain,)+
                }
            }

            /// Incorporates a message from the task.
            pub fn update(&mut self, message: &Event) {
                match self {
                    $(Self::$kind(detail) => detail.update(message),)+
                    _ => {}
                }
            }
        }

        impl fmt::Display for TaskDetail {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                match self {
                    $(Self::$kind(detail) => detail.fmt(f),)+
                    _ => Ok(()),
                }
            }
        }
    };
}

task_details! {
    Fight(FightDetail), Recruit(RecruitDetail), Infrast(InfrastDetail),
    Roguelike(RoguelikeDetail), Depot(DepotDetail), OperBox(OperBoxDetail);
    StartUp, CloseDown, Mall, Award, Copilot, SSSCopilot, ParadoxCopilot,
    Reclamation, Custom, SingleStep, VideoRecognition, SwitchTheme, OperProgress,
    StrongholdProtocol,
}

/// The results of a `Fight` task.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FightDetail {
    /// The limit in the original plan, before any reconnection.
    pub target: Option<u32>,
    /// The number of battles that reached the settlement screen.
    pub completed: u32,
    /// The most recent successful reading before a battle.
    pub sanity: Option<Sanity>,
    /// The number of battles started. An operation in series counts as several battles.
    pub times: u32,
    /// The number of battles in one operation, as currently selected in the game. It is 0 if it
    /// was never recognized.
    pub series: u32,
    /// The number of sanity potions used, including the expiring ones.
    pub medicine: u32,
    /// The number of sanity potions used beyond the limit of the task, because they were about to
    /// expire.
    pub expiring_medicine: u32,
    /// The amount of Originium used.
    pub stone: u32,
    /// Recognized settlements in order. A settlement can cover several battles.
    pub settlements: Vec<Settlement>,
}

/// A sanity reading and the local time reported by MaaCore.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sanity {
    pub current: i64,
    pub max: i64,
    pub report_time: String,
}

/// The drops and series count recognized on one settlement screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settlement {
    pub stage: String,
    pub times: Option<u32>,
    pub drops: Vec<ItemDrop>,
}

/// A dropped item. It appears only once in a list, and the lists are sorted by name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemDrop {
    /// The ID of the item in the data of the game.
    pub id: String,
    /// The name of the item in the language of the game client.
    pub name: String,
    /// The number of items.
    pub count: u32,
}

impl FightDetail {
    fn update(&mut self, message: &Event) {
        if message.is_battle_start() {
            self.times += self.series.max(1);
        }
        match message.step_name() {
            // FightTimes.times_finished restarts at zero after re-login. Count the same
            // steps as MaaCore so a failed drop recognition does not erase progress.
            Some(StepName::EndOfAction | StepName::EndOfActionAnnihilation) => {
                self.completed += self.series.max(1);
            }
            Some(StepName::StoneConfirm) => self.stone += 1,
            _ => {}
        }
        let EventKind::SubTaskExtraInfo(info) = &message.kind else {
            return;
        };
        match info {
            ExtraInfo::FightTimes {
                series: Some(series),
                ..
            } => self.series = *series,
            ExtraInfo::SanityBeforeStage {
                current_sanity: Some(current),
                max_sanity: Some(max),
                report_time,
            } => {
                self.sanity = Some(Sanity {
                    current: *current,
                    max: *max,
                    report_time: report_time.clone(),
                });
            }
            ExtraInfo::UseMedicine {
                count, is_expiring, ..
            } => {
                self.medicine += count;
                if *is_expiring {
                    self.expiring_medicine += count;
                }
            }
            ExtraInfo::StageDrops {
                drops,
                stage,
                cur_times,
                ..
            } => {
                let mut items = Vec::new();
                for drop in drops {
                    add_item(&mut items, &drop.item_id, &drop.item_name, drop.quantity);
                }
                self.settlements.push(Settlement {
                    stage: stage.code.clone(),
                    times: *cur_times,
                    drops: items,
                });
            }
            _ => {}
        }
    }

    /// Totals the items from all recognized settlement screens.
    pub fn total_drops(&self) -> Vec<ItemDrop> {
        let mut total = Vec::new();
        for item in self.settlements.iter().flat_map(|s| &s.drops) {
            add_item(&mut total, &item.id, &item.name, item.count);
        }
        total
    }
}

fn add_item(items: &mut Vec<ItemDrop>, id: &str, name: &str, count: u32) {
    match items.binary_search_by(|item| (item.name.as_str(), item.id.as_str()).cmp(&(name, id))) {
        Ok(index) => items[index].count += count,
        Err(index) => items.insert(index, ItemDrop {
            id: id.into(),
            name: name.into(),
            count,
        }),
    }
}

impl fmt::Display for FightDetail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self == &Self::default() {
            return Ok(());
        }

        write!(f, "Fight")?;
        let mut stages = self
            .settlements
            .iter()
            .map(|s| s.stage.as_str())
            .filter(|s| !s.is_empty());
        let stage = stages
            .next()
            .filter(|first| stages.all(|next| *first == next));
        if let Some(stage) = stage {
            write!(f, " {stage}")?;
        }
        write!(f, " {}", self.completed)?;
        if let Some(target) = self.target {
            write!(f, "/{target}")?;
        }
        write!(f, " completed")?;
        if self.times != self.completed {
            write!(f, " ({} started)", self.times)?;
        }
        if let Some(sanity) = &self.sanity {
            write!(
                f,
                ", sanity {}/{} at {}",
                sanity.current, sanity.max, sanity.report_time
            )?;
        }
        if self.medicine != 0 {
            write!(f, ", used {} medicine", self.medicine)?;
        }
        if self.expiring_medicine != 0 {
            write!(f, " ({} expiring)", self.expiring_medicine)?;
        }
        if self.stone != 0 {
            write!(f, ", used {} stone", self.stone)?;
        }
        if !self.settlements.is_empty() {
            writeln!(f, ", drops:")?;
            for (i, settlement) in self.settlements.iter().enumerate() {
                write!(f, "{}.", i + 1)?;
                if stage.is_none() && !settlement.stage.is_empty() {
                    write!(f, " {}", settlement.stage)?;
                }
                if let Some(times @ 2..) = settlement.times {
                    write!(f, " (×{times})")?;
                }
                write_items(f, &settlement.drops)?;
                writeln!(f)?;
            }
            write!(f, "total drops:")?;
            write_items(f, &self.total_drops())?;
        }
        writeln!(f)
    }
}

fn write_items(f: &mut fmt::Formatter<'_>, items: &[ItemDrop]) -> fmt::Result {
    for (i, ItemDrop { name, count, .. }) in items.iter().enumerate() {
        let separator = if i == 0 { "" } else { "," };
        write!(f, "{separator} {name} × {count}")?;
    }
    Ok(())
}

/// The most recent inventory scan. A final scan can still belong to a failed task.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepotDetail {
    pub done: bool,
    pub data: BTreeMap<String, u64>,
}

impl DepotDetail {
    fn update(&mut self, message: &Event) {
        if let EventKind::SubTaskExtraInfo(ExtraInfo::DepotInfo(scan)) = &message.kind {
            self.done = scan.done;
            self.data.clone_from(&scan.data);
        }
    }
}

fn write_scan(f: &mut fmt::Formatter<'_>, done: bool, count: usize, what: &str) -> fmt::Result {
    if done || count != 0 {
        let suffix = if done { "" } else { " (partial)" };
        writeln!(f, "Recognized {count} {what}{suffix}")?;
    }
    Ok(())
}

impl fmt::Display for DepotDetail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_scan(f, self.done, self.data.len(), "item types")
    }
}

/// The owned operators recognized so far, without the full operator catalog.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperBoxDetail {
    pub done: bool,
    pub own_opers: Vec<OwnedOperator>,
}

impl OperBoxDetail {
    fn update(&mut self, message: &Event) {
        if let EventKind::SubTaskExtraInfo(ExtraInfo::OperBoxInfo(scan)) = &message.kind {
            self.done = scan.done;
            self.own_opers.clone_from(&scan.own_opers);
        }
    }
}

impl fmt::Display for OperBoxDetail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_scan(f, self.done, self.own_opers.len(), "operators")
    }
}

/// The results of a `Recruit` task.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RecruitDetail {
    /// The detected tags in the order of detection. Refreshing the tags of a slot adds another
    /// entry.
    pub detected: Vec<DetectedTags>,
}

/// The tags of a recruitment slot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DetectedTags {
    /// The names of the tags in the language of the game client.
    pub tags: Vec<String>,
    /// The rarity guaranteed by the best combination of the tags.
    pub level: u32,
    /// The action taken on the slot, or `None` if it was left as it is.
    pub action: Option<RecruitAction>,
}

/// An action taken on a recruitment slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecruitAction {
    Refreshed,
    Recruited,
}

impl RecruitDetail {
    fn update(&mut self, message: &Event) {
        if let EventKind::SubTaskExtraInfo(ExtraInfo::RecruitResult { tags, level, .. }) =
            &message.kind
        {
            self.detected.push(DetectedTags {
                tags: tags.clone(),
                level: *level,
                action: None,
            });
            return;
        }
        let action = match message.step_name() {
            Some(StepName::RecruitRefreshConfirm) => RecruitAction::Refreshed,
            Some(StepName::RecruitConfirm) => RecruitAction::Recruited,
            _ => return,
        };
        if let Some(last) = self.detected.last_mut() {
            last.action = Some(action);
        }
    }

    /// Returns how many slots ended with this action.
    pub fn count(&self, action: RecruitAction) -> usize {
        self.detected
            .iter()
            .filter(|detected| detected.action == Some(action))
            .count()
    }
}

impl fmt::Display for RecruitDetail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.detected.is_empty() {
            return Ok(());
        }

        writeln!(f, "Detected tags:")?;
        for (i, detected) in self.detected.iter().enumerate() {
            let stars = "★".repeat(detected.level as usize);
            let tags = join_or_unknown(&detected.tags);
            write!(f, "{}. {stars} {tags}", i + 1)?;
            match detected.action {
                Some(RecruitAction::Refreshed) => writeln!(f, ", Refreshed")?,
                Some(RecruitAction::Recruited) => writeln!(f, ", Recruited")?,
                None => writeln!(f)?,
            }
        }
        for (action, name) in [
            (RecruitAction::Recruited, "Recruited"),
            (RecruitAction::Refreshed, "Refreshed"),
        ] {
            let count = self.count(action);
            if count > 0 {
                writeln!(f, "{name} {count} times")?;
            }
        }
        Ok(())
    }
}

fn join_or_unknown(names: &[String]) -> String {
    if names.is_empty() {
        "unknown".to_owned()
    } else {
        names.join(", ")
    }
}

/// The results of an `Infrast` task.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InfrastDetail {
    /// The rooms with a known product or known operators, sorted by facility and index.
    pub rooms: Vec<InfrastRoom>,
}

/// A room of the base.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InfrastRoom {
    /// The type of the room.
    pub facility: Facility,
    /// The index of the room among those of the same type, starting from 0.
    pub index: u32,
    /// The product, which is only known for factories and trading posts.
    pub product: Option<String>,
    /// The operators that a custom plan assigns to the room. MaaCore does not report the operators
    /// that it chooses itself.
    pub operators: Vec<String>,
    /// The operators from which a custom plan fills the remaining places.
    pub candidates: Vec<String>,
}

impl InfrastDetail {
    fn update(&mut self, message: &Event) {
        let EventKind::SubTaskExtraInfo(info) = &message.kind else {
            return;
        };
        match info {
            // The product of the others is always the same.
            ExtraInfo::ProductOfFacility { room, product }
                if matches!(room.facility, Facility::Mfg | Facility::Trade) =>
            {
                self.room(*room).product = Some(product.clone());
            }
            ExtraInfo::CustomInfrastRoomOperators {
                room,
                names,
                candidates,
            } => {
                let assigned = self.room(*room);
                assigned.operators.clone_from(names);
                assigned.candidates.clone_from(candidates);
            }
            _ => {}
        }
    }

    fn room(&mut self, Room { facility, index }: Room) -> &mut InfrastRoom {
        let i = self
            .rooms
            .binary_search_by_key(&(facility, index), |room| (room.facility, room.index))
            .unwrap_or_else(|i| {
                self.rooms.insert(i, InfrastRoom {
                    facility,
                    index,
                    product: None,
                    operators: Vec::new(),
                    candidates: Vec::new(),
                });
                i
            });
        &mut self.rooms[i]
    }
}

impl fmt::Display for InfrastDetail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for room in &self.rooms {
            write!(f, "{}", room.facility)?;
            if let Some(product) = &room.product {
                write!(f, "({product})")?;
            }
            write!(f, " with operators: {}", join_or_unknown(&room.operators))?;
            if !room.candidates.is_empty() {
                write!(f, ", [{}]", room.candidates.join(", "))?;
            }
            writeln!(f)?;
        }
        Ok(())
    }
}

/// The results of a `Roguelike` task.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoguelikeDetail {
    /// The explorations in order. The first one may have been in progress before the task.
    pub explorations: Vec<Exploration>,
}

/// An exploration of a `Roguelike` task.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Exploration {
    /// The outcome, or `None` if the exploration continues or the task ended before it.
    pub outcome: Option<ExplorationOutcome>,
    /// The number of originium ingots invested, or `None` if there was no investment.
    pub invested: Option<i64>,
    /// The experience gained, or `None` if MaaCore did not report it, which it only does in some
    /// modes.
    pub exp: Option<i64>,
}

/// The outcome of an exploration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExplorationOutcome {
    Passed,
    Failed,
    Abandoned,
}

impl RoguelikeDetail {
    fn update(&mut self, message: &Event) {
        match message.step_name() {
            Some(StepName::StartExplore) => self.explorations.push(Exploration::default()),
            Some(StepName::GamePass) => {
                self.current().outcome = Some(ExplorationOutcome::Passed);
            }
            // An exploration left over from before is abandoned without the first step.
            Some(StepName::ExitThenAbandon | StepName::AbandonConfirm) => {
                self.current().outcome = Some(ExplorationOutcome::Abandoned);
            }
            // This also appears after abandoning. A lost battle alone does not end the exploration.
            Some(StepName::MissionFailedFlag2) => {
                self.current()
                    .outcome
                    .get_or_insert(ExplorationOutcome::Failed);
            }
            _ => {}
        }
        match &message.kind {
            EventKind::SubTaskExtraInfo(ExtraInfo::RoguelikeInvestment { count, .. }) => {
                *self.current().invested.get_or_insert_default() += count;
            }
            EventKind::SubTaskExtraInfo(ExtraInfo::RoguelikeSettlement(settlement)) => {
                self.current().exp = settlement.exp
            }
            _ => {}
        }
    }

    fn current(&mut self) -> &mut Exploration {
        if self.explorations.is_empty() {
            self.explorations.push(Exploration::default());
        }
        let last = self.explorations.len() - 1;
        &mut self.explorations[last]
    }
}

impl fmt::Display for RoguelikeDetail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.explorations.is_empty() {
            return Ok(());
        }

        writeln!(f, "Explorations:")?;
        for (i, exploration) in self.explorations.iter().enumerate() {
            write!(f, "{}. {}", i + 1, outcome_name(exploration.outcome))?;
            if let Some(invested) = exploration.invested {
                write!(f, ", invest {invested} originium ingots")?;
            }
            if let Some(exp) = exploration.exp {
                write!(f, ", gained {exp} exp")?;
            }
            writeln!(f, ";")?;
        }

        let counts: Vec<_> = [
            Some(ExplorationOutcome::Passed),
            Some(ExplorationOutcome::Failed),
            Some(ExplorationOutcome::Abandoned),
            None,
        ]
        .into_iter()
        .filter_map(|outcome| {
            let count = self
                .explorations
                .iter()
                .filter(|exploration| exploration.outcome == outcome)
                .count();
            (count > 0).then(|| format!("{} {count}", outcome_name(outcome)))
        })
        .collect();
        let invested: i64 = self.explorations.iter().filter_map(|e| e.invested).sum();
        let exp: i64 = self.explorations.iter().filter_map(|e| e.exp).sum();
        writeln!(f, "Summary:\n{}", counts.join(", "))?;
        writeln!(f, "Total invest {invested} originium ingots")?;
        writeln!(f, "Total gained {exp} exp")
    }
}

fn outcome_name(outcome: Option<ExplorationOutcome>) -> &'static str {
    match outcome {
        Some(ExplorationOutcome::Passed) => "Passed",
        Some(ExplorationOutcome::Failed) => "Failed",
        Some(ExplorationOutcome::Abandoned) => "Abandoned",
        None => "Unknown",
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_callback::{DropItem, Step, StepName::*, SubTask, SubTaskInfo};

    use super::*;

    fn step(task: StepName) -> Event {
        Event::new(EventKind::SubTaskStart(SubTaskInfo {
            subtask: Some(SubTask::ProcessTask),
            details: Some(Step {
                task: Some(task),
                exec_times: None,
                max_times: None,
            }),
        }))
    }

    fn extra(info: ExtraInfo) -> Event {
        Event::new(EventKind::SubTaskExtraInfo(info))
    }

    fn collect(kind: TaskType, messages: impl IntoIterator<Item = Event>) -> TaskDetail {
        let mut detail = TaskDetail::new(kind);
        for message in messages {
            detail.update(&message);
        }
        detail
    }

    fn fight_times(series: Option<u32>) -> Event {
        extra(ExtraInfo::FightTimes {
            times_finished: None,
            finished: None,
            series,
            sanity_cost: None,
        })
    }

    fn drops(stage: &str, cur_times: Option<u32>, drops: &[(&str, u32)]) -> Event {
        let drops = drops
            .iter()
            .map(|&(name, quantity)| DropItem {
                drop_type: "NORMAL_DROP".into(),
                item_id: format!("id-{name}"),
                item_name: name.to_owned(),
                quantity,
            })
            .collect();
        extra(ExtraInfo::StageDrops {
            stage: Box::new(maa_callback::Stage {
                code: stage.to_owned(),
                id: None,
            }),
            stars: 3,
            cur_times,
            annihilation_weekly_process: None,
            stats: vec![],
            drops,
        })
    }

    fn tags(level: u32, tags: [&str; 2]) -> Event {
        extra(ExtraInfo::RecruitResult {
            level,
            result: vec![],
            tags: tags.map(str::to_owned).into(),
        })
    }

    fn product(facility: Facility, index: u32) -> Event {
        extra(ExtraInfo::ProductOfFacility {
            room: Room { facility, index },
            product: "Product".into(),
        })
    }

    fn operators(facility: Facility, index: u32, names: &[&str], candidates: &[&str]) -> Event {
        extra(ExtraInfo::CustomInfrastRoomOperators {
            room: Room { facility, index },
            names: names.iter().copied().map(str::to_owned).collect(),
            candidates: candidates.iter().copied().map(str::to_owned).collect(),
        })
    }

    fn invest(count: i64) -> Event {
        extra(ExtraInfo::RoguelikeInvestment {
            count,
            total: count,
            deposit: 100,
        })
    }

    #[test]
    fn fight() {
        let detail = collect(TaskType::Fight, [
            extra(ExtraInfo::UseMedicine {
                count: 1,
                is_expiring: true,
                medicines: vec![],
            }),
            fight_times(Some(2)),
            step(StartButton2),
            step(EndOfAction),
            drops("TS-9", Some(2), &[("B", 2), ("A", 1)]),
            step(StoneConfirm),
            step(StoneConfirm),
            fight_times(Some(2)),
            step(StartButton2),
            step(EndOfAction),
            drops("TS-9", Some(2), &[("A", 1), ("C", 3)]),
        ]);
        assert_eq!(
            detail.to_string(),
            "Fight TS-9 4 completed, used 1 medicine (1 expiring), used 2 stone, drops:\n\
             1. (×2) A × 1, B × 2\n\
             2. (×2) A × 1, C × 3\n\
             total drops: A × 2, B × 2, C × 3\n",
        );
    }

    #[test]
    fn fight_across_attempts() {
        let mut detail = FightDetail {
            target: Some(12),
            ..FightDetail::default()
        };
        let sanity = |current, time: &str| {
            extra(ExtraInfo::SanityBeforeStage {
                report_time: time.into(),
                current_sanity: current,
                max_sanity: Some(150),
            })
        };
        for message in [
            sanity(Some(100), "12:00"),
            fight_times(Some(3)),
            step(StartButton2),
            step(EndOfAction),
            // Drop recognition failed and the game went offline.
            Event::new(EventKind::TaskChainStart),
            sanity(Some(82), "12:10"),
            extra(ExtraInfo::FightTimes {
                times_finished: Some(0),
                finished: None,
                series: Some(1),
                sanity_cost: None,
            }),
            step(AnnihilationConfirm),
            step(EndOfActionAnnihilation),
            sanity(None, "12:20"),
            step(StartButton2),
        ] {
            detail.update(&message);
        }
        assert_eq!(
            detail.to_string(),
            "Fight 4/12 completed (5 started), sanity 82/150 at 12:10\n"
        );
    }

    #[test]
    fn recognition_replaces_intermediate_snapshots() {
        let scan = |done, count| {
            extra(ExtraInfo::DepotInfo(maa_callback::Depot {
                done,
                data: BTreeMap::from([("30011".to_owned(), count)]),
            }))
        };
        let detail = collect(TaskType::Depot, [scan(false, 2), scan(true, 5)]);
        let TaskDetail::Depot(depot) = detail else {
            panic!("expected inventory");
        };
        assert!(depot.done);
        assert_eq!(depot.data["30011"], 5);

        let roster = |done, level| {
            extra(ExtraInfo::OperBoxInfo(maa_callback::OperBox {
                done,
                all_opers: vec![],
                own_opers: vec![OwnedOperator {
                    id: "char_002_amiya".into(),
                    name: "Amiya".into(),
                    own: true,
                    elite: 1,
                    level,
                    potential: 2,
                    rarity: 5,
                }],
            }))
        };
        let detail = collect(TaskType::OperBox, [roster(false, 30), roster(true, 31)]);
        let result = serde_json::to_value(detail).unwrap();
        let scan = &result["OperBox"];
        assert!(scan.get("all_opers").is_none());
        assert_eq!(scan["own_opers"].as_array().unwrap().len(), 1);
        assert_eq!(scan["own_opers"][0]["level"], 31);
    }

    #[test]
    fn fight_with_unrecognized_values() {
        let detail = collect(TaskType::Fight, [
            step(StartButton2),
            step(EndOfAction),
            drops("", None, &[]),
            fight_times(Some(3)),
            step(StartButton2),
            step(EndOfAction),
            drops("", None, &[("A", 1), ("A", 2)]),
            fight_times(None),
            step(StartButton2),
            step(EndOfAction),
            drops("1-7", None, &[]),
        ]);
        assert_eq!(
            detail.to_string(),
            "Fight 1-7 7 completed, drops:\n\
             1.\n\
             2. A × 3\n\
             3.\n\
             total drops: A × 3\n",
        );
    }

    #[test]
    fn recruit() {
        let detail = collect(TaskType::Recruit, [
            tags(3, ["A", "B"]),
            step(RecruitRefreshConfirm),
            tags(4, ["C", "D"]),
            step(RecruitConfirm),
            tags(3, ["E", "F"]),
            step(RecruitRefreshConfirm),
            tags(4, ["G", "H"]),
            step(RecruitConfirm),
            tags(5, ["I", "J"]),
        ]);
        assert_eq!(
            detail.to_string(),
            "Detected tags:\n\
             1. ★★★ A, B, Refreshed\n\
             2. ★★★★ C, D, Recruited\n\
             3. ★★★ E, F, Refreshed\n\
             4. ★★★★ G, H, Recruited\n\
             5. ★★★★★ I, J\n\
             Recruited 2 times\n\
             Refreshed 2 times\n",
        );

        let detail = collect(TaskType::Recruit, [
            tags(3, ["A", "B"]),
            step(RecruitConfirm),
        ]);
        assert_eq!(
            detail.to_string(),
            "Detected tags:\n\
             1. ★★★ A, B, Recruited\n\
             Recruited 1 times\n",
        );

        let detail = collect(TaskType::Recruit, [
            tags(3, ["A", "B"]),
            step(RecruitRefreshConfirm),
            tags(4, ["C", "D"]),
        ]);
        assert_eq!(
            detail.to_string(),
            "Detected tags:\n\
             1. ★★★ A, B, Refreshed\n\
             2. ★★★★ C, D\n\
             Refreshed 1 times\n",
        );
    }

    #[test]
    fn infrast() {
        let detail = collect(TaskType::Infrast, [
            operators(Facility::Office, 1, &[], &[]),
            product(Facility::Office, 1),
            product(Facility::Mfg, 1),
            operators(Facility::Mfg, 1, &["A", "B"], &["C", "D"]),
        ]);
        assert_eq!(
            detail.to_string(),
            "Mfg(Product) with operators: A, B, [C, D]\n\
             Office with operators: unknown\n",
        );

        let TaskDetail::Infrast(detail) = collect(TaskType::Infrast, [
            operators(Facility::Unknown, 1, &["A"], &[]),
            product(Facility::Trade, 1),
            product(Facility::Trade, 0),
        ]) else {
            panic!("not an infrast detail");
        };
        let rooms: Vec<_> = detail.rooms.iter().map(|r| (r.facility, r.index)).collect();
        assert_eq!(rooms, [
            (Facility::Trade, 0),
            (Facility::Trade, 1),
            (Facility::Unknown, 1),
        ]);
    }

    #[test]
    fn roguelike() {
        let detail = collect(TaskType::Roguelike, [
            step(StartExplore),
            invest(10),
            extra(ExtraInfo::RoguelikeSettlement(Box::new(
                maa_callback::Settlement {
                    exp: Some(100),
                    ..Default::default()
                },
            ))),
            step(MissionFailedFlag2),
            step(StartExplore),
            invest(17),
            // The exploration continues after a lost battle.
            step(MissionFailedFlag),
            invest(1),
            step(GamePass),
            extra(ExtraInfo::RoguelikeSettlement(Box::new(
                maa_callback::Settlement {
                    exp: Some(200),
                    ..Default::default()
                },
            ))),
            step(StartExplore),
            step(MissionFailedFlag),
        ]);
        assert_eq!(
            detail.to_string(),
            "Explorations:\n\
             1. Failed, invest 10 originium ingots, gained 100 exp;\n\
             2. Passed, invest 18 originium ingots, gained 200 exp;\n\
             3. Unknown;\n\
             Summary:\n\
             Passed 1, Failed 1, Unknown 1\n\
             Total invest 28 originium ingots\n\
             Total gained 300 exp\n",
        );

        // This one was in progress already.
        let detail = collect(TaskType::Roguelike, [
            invest(5),
            step(ExitThenAbandon),
            step(AbandonConfirm),
            extra(ExtraInfo::RoguelikeSettlement(Box::new(
                maa_callback::Settlement {
                    exp: None,
                    ..Default::default()
                },
            ))),
            step(MissionFailedFlag2),
        ]);
        assert_eq!(
            detail.to_string(),
            "Explorations:\n\
             1. Abandoned, invest 5 originium ingots;\n\
             Summary:\n\
             Abandoned 1\n\
             Total invest 5 originium ingots\n\
             Total gained 0 exp\n",
        );

        // This one was abandoned right at the beginning.
        let TaskDetail::Roguelike(detail) = collect(TaskType::Roguelike, [
            step(AbandonConfirm),
            step(MissionFailedFlag2),
            step(StartExplore),
        ]) else {
            panic!("not a roguelike detail");
        };
        let outcomes: Vec<_> = detail.explorations.iter().map(|e| e.outcome).collect();
        assert_eq!(outcomes, [Some(ExplorationOutcome::Abandoned), None]);
    }

    #[test]
    fn nothing_to_record() {
        assert_eq!(TaskDetail::new(TaskType::Copilot), TaskDetail::Copilot);
        for (kind, messages) in [
            (TaskType::Fight, vec![step(RecruitConfirm)]),
            (TaskType::Recruit, vec![step(RecruitConfirm)]),
            (TaskType::Infrast, vec![product(Facility::Dorm, 0)]),
            (TaskType::Roguelike, vec![step(MissionFailedFlag)]),
        ] {
            let detail = collect(kind, messages);
            assert_eq!(detail, TaskDetail::new(kind));
            assert_eq!(detail.to_string(), "");
        }
    }
}
