use std::fmt;

use maa_types::{MessageKind, TaskType};
use maa_worker::CoreMessage;
use serde::{Deserialize, Serialize};
use serde_json::{Result, Value};

/// The results of a task, collected from the messages of MaaCore.
///
/// They add up over all attempts if the task is continued after the game has gone offline.
///
/// The [`Display`](fmt::Display) implementation writes the lines for the summary of a run, each
/// ending with a line break. It writes nothing if there are no results yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TaskDetail {
    Fight(FightDetail),
    Recruit(RecruitDetail),
    Infrast(InfrastDetail),
    Roguelike(RoguelikeDetail),
}

impl TaskDetail {
    /// Creates empty results, or returns `None` if MaaCore reports nothing worth collecting for
    /// this type of task.
    pub(crate) fn new(kind: TaskType) -> Option<Self> {
        match kind {
            TaskType::Fight => Some(Self::Fight(FightDetail::default())),
            TaskType::Recruit => Some(Self::Recruit(RecruitDetail::default())),
            TaskType::Infrast => Some(Self::Infrast(InfrastDetail::default())),
            TaskType::Roguelike => Some(Self::Roguelike(RoguelikeDetail::default())),
            _ => None,
        }
    }

    /// Adds what a message of the task reports.
    pub(crate) fn update(&mut self, message: &CoreMessage) {
        let kind = message.kind;
        if !matches!(
            kind,
            MessageKind::SubTaskStart | MessageKind::SubTaskExtraInfo
        ) {
            return;
        }
        let message: Value = serde_json::from_str(message.details.get()).unwrap_or_default();
        let details = &message["details"];
        let step = match kind {
            MessageKind::SubTaskExtraInfo => &message["what"],
            _ if message["subtask"] == "ProcessTask" => &details["task"],
            _ => return,
        };
        let Some(step) = step.as_str() else { return };

        let result = match self {
            Self::Fight(detail) => detail.update(kind, step, details),
            Self::Recruit(detail) => detail.update(step, details),
            Self::Infrast(detail) => detail.update(step, details),
            Self::Roguelike(detail) => detail.update(step, details),
        };
        if let Err(error) = result {
            log::debug!("Unexpected content of {step}: {error}");
        }
    }
}

impl fmt::Display for TaskDetail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fight(detail) => detail.fmt(f),
            Self::Recruit(detail) => detail.fmt(f),
            Self::Infrast(detail) => detail.fmt(f),
            Self::Roguelike(detail) => detail.fmt(f),
        }
    }
}

/// The results of a `Fight` task.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FightDetail {
    /// The first stage whose drops were recognized.
    pub stage: Option<String>,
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
    /// The drops of each operation. Operations whose drops were not recognized are missing.
    pub drops: Vec<Vec<ItemDrop>>,
    /// The sum of all drops.
    pub total_drops: Vec<ItemDrop>,
}

/// A dropped item. It appears only once in a list, and the lists are sorted by name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemDrop {
    /// The ID of the item in the data of the game.
    pub id: String,
    /// The name of the item in the language of the game client.
    pub name: String,
    /// The number of items.
    pub count: u32,
}

impl FightDetail {
    fn update(&mut self, kind: MessageKind, step: &str, details: &Value) -> Result<()> {
        #[derive(Deserialize)]
        struct FightTimes {
            /// Missing if MaaCore could not recognize it.
            series: Option<u32>,
        }

        #[derive(Deserialize)]
        struct UseMedicine {
            count: u32,
            is_expiring: bool,
        }

        #[derive(Deserialize)]
        struct StageDrops {
            drops: Vec<Drop>,
            stage: Stage,
        }

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Drop {
            item_id: String,
            item_name: String,
            quantity: u32,
        }

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Stage {
            /// Empty if MaaCore could not recognize it.
            stage_code: String,
        }

        match step {
            "FightTimes" => {
                if let Some(series) = FightTimes::deserialize(details)?.series {
                    self.series = series;
                }
            }
            // The battle starts even if nobody knows how many there are.
            "StartButton2" | "AnnihilationConfirm" => self.times += self.series.max(1),
            "StoneConfirm" => self.stone += 1,
            // This arrives after the game has confirmed it. If the game goes offline in between, it
            // does not count: otherwise the rest of the task might not use any.
            "UseMedicine" if kind == MessageKind::SubTaskExtraInfo => {
                let used = UseMedicine::deserialize(details)?;
                self.medicine += used.count;
                if used.is_expiring {
                    self.expiring_medicine += used.count;
                }
            }
            "StageDrops" => {
                let StageDrops { drops, stage } = StageDrops::deserialize(details)?;
                if self.stage.is_none() && !stage.stage_code.is_empty() {
                    self.stage = Some(stage.stage_code);
                }
                // The same item can be both a regular and an extra drop.
                let mut items = Vec::new();
                for drop in drops {
                    let item = ItemDrop {
                        id: drop.item_id,
                        name: drop.item_name,
                        count: drop.quantity,
                    };
                    add_item(&mut self.total_drops, item.clone());
                    add_item(&mut items, item);
                }
                self.drops.push(items);
            }
            _ => {}
        }
        Ok(())
    }
}

fn add_item(items: &mut Vec<ItemDrop>, item: ItemDrop) {
    match items.binary_search_by(|other| (&other.name, &other.id).cmp(&(&item.name, &item.id))) {
        Ok(index) => items[index].count += item.count,
        Err(index) => items.insert(index, item),
    }
}

impl fmt::Display for FightDetail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.stage.is_none() && self.drops.is_empty() {
            return Ok(());
        }

        write!(f, "Fight")?;
        if let Some(stage) = &self.stage {
            write!(f, " {stage}")?;
        }
        if self.times != 0 {
            write!(f, " × {}", self.times)?;
        }
        if self.medicine != 0 {
            write!(f, ", sanity potions × {}", self.medicine)?;
        }
        if self.expiring_medicine != 0 {
            write!(f, " ({} expiring)", self.expiring_medicine)?;
        }
        if self.stone != 0 {
            write!(f, ", Originium × {}", self.stone)?;
        }
        if !self.drops.is_empty() {
            writeln!(f, ", drops:")?;
            for (i, items) in self.drops.iter().enumerate() {
                write!(f, "{}.", i + 1)?;
                write_items(f, items)?;
                writeln!(f)?;
            }
            write!(f, "total drops:")?;
            write_items(f, &self.total_drops)?;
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
    fn update(&mut self, step: &str, details: &Value) -> Result<()> {
        #[derive(Deserialize)]
        struct RecruitResult {
            tags: Vec<String>,
            level: u32,
        }

        let action = match step {
            "RecruitResult" => {
                let RecruitResult { tags, level } = RecruitResult::deserialize(details)?;
                self.detected.push(DetectedTags {
                    tags,
                    level,
                    action: None,
                });
                return Ok(());
            }
            "RecruitRefreshConfirm" => RecruitAction::Refreshed,
            "RecruitConfirm" => RecruitAction::Recruited,
            _ => return Ok(()),
        };
        if let Some(last) = self.detected.last_mut() {
            last.action = Some(action);
        }
        Ok(())
    }

    pub(crate) fn count(&self, action: RecruitAction) -> usize {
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
                writeln!(f, "{name} × {count}")?;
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

/// A type of room in the base, named as in MaaCore.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
pub enum Facility {
    Control,
    Mfg,
    Trade,
    Power,
    Office,
    Reception,
    Dorm,
    Processing,
    Training,
    Recycle,
    #[serde(other)]
    Unknown,
}

impl InfrastDetail {
    fn update(&mut self, step: &str, details: &Value) -> Result<()> {
        #[derive(Deserialize)]
        struct ProductOfFacility {
            facility: Facility,
            index: u32,
            product: String,
        }

        #[derive(Deserialize)]
        struct CustomInfrastRoomOperators {
            facility: Facility,
            index: u32,
            names: Vec<String>,
            candidates: Vec<String>,
        }

        match step {
            "ProductOfFacility" => {
                let room = ProductOfFacility::deserialize(details)?;
                // The product of the others is always the same.
                if matches!(room.facility, Facility::Mfg | Facility::Trade) {
                    self.room(room.facility, room.index).product = Some(room.product);
                }
            }
            "CustomInfrastRoomOperators" => {
                let assigned = CustomInfrastRoomOperators::deserialize(details)?;
                let room = self.room(assigned.facility, assigned.index);
                room.operators = assigned.names;
                room.candidates = assigned.candidates;
            }
            _ => {}
        }
        Ok(())
    }

    fn room(&mut self, facility: Facility, index: u32) -> &mut InfrastRoom {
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
            write!(f, "{}", room.facility.room_name(room.index))?;
            if let Some(product) = room.product.as_deref().filter(|s| !s.is_empty()) {
                write!(f, ": {product}")?;
            }
            if !room.operators.is_empty() {
                write!(f, ", operators: {}", room.operators.join(", "))?;
            }
            if !room.candidates.is_empty() {
                write!(f, ", candidates: {}", room.candidates.join(", "))?;
            }
            writeln!(f)?;
        }
        Ok(())
    }
}

impl Facility {
    /// Returns the in-game name of the room at this zero-based index within the facility type.
    pub fn room_name(self, index: u32) -> String {
        let number = u64::from(index) + 1;
        match self {
            Self::Control => "Control Center".into(),
            Self::Mfg => format!("Factory {number}"),
            Self::Trade => format!("Trading Post {number}"),
            Self::Power => format!("Power Plant {number}"),
            Self::Office => "Office".into(),
            Self::Reception => "Reception Room".into(),
            Self::Dorm => format!("Dormitory {number}"),
            Self::Processing => "Workshop".into(),
            Self::Training => "Training Room".into(),
            Self::Recycle => "Recycling Station".into(),
            Self::Unknown => "Unknown room".into(),
        }
    }
}

impl fmt::Display for Facility {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Control => "Control",
            Self::Mfg => "Mfg",
            Self::Trade => "Trade",
            Self::Power => "Power",
            Self::Office => "Office",
            Self::Reception => "Reception",
            Self::Dorm => "Dorm",
            Self::Processing => "Processing",
            Self::Training => "Training",
            Self::Recycle => "Recycle",
            Self::Unknown => "Unknown",
        })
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
    fn update(&mut self, step: &str, details: &Value) -> Result<()> {
        #[derive(Deserialize)]
        struct RoguelikeInvestment {
            count: i64,
        }

        #[derive(Deserialize)]
        struct RoguelikeSettlement {
            /// The recognized text, unlike the other numbers. Missing if there was none.
            exp: Option<String>,
        }

        match step {
            "StartExplore" => self.explorations.push(Exploration::default()),
            "GamePass" => self.current().outcome = Some(ExplorationOutcome::Passed),
            // An exploration left over from before is abandoned without the first step.
            "ExitThenAbandon" | "AbandonConfirm" => {
                self.current().outcome = Some(ExplorationOutcome::Abandoned);
            }
            // This also appears after abandoning. `MissionFailedFlag` only means a lost battle,
            // after which the exploration may continue.
            "MissionFailedFlag2" => {
                let outcome = &mut self.current().outcome;
                outcome.get_or_insert(ExplorationOutcome::Failed);
            }
            "RoguelikeInvestment" => {
                let count = RoguelikeInvestment::deserialize(details)?.count;
                *self.current().invested.get_or_insert_default() += count;
            }
            "RoguelikeSettlement" => {
                let exp = RoguelikeSettlement::deserialize(details)?.exp;
                self.current().exp = exp.and_then(|exp| exp.trim().parse().ok());
            }
            _ => {}
        }
        Ok(())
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
    use serde_json::{json, value::to_raw_value};

    use super::*;

    /// The message when MaaCore starts a step of a task.
    fn step(name: &str) -> (MessageKind, Value) {
        let message = json!({
            "subtask": "ProcessTask",
            "details": { "task": name, "exec_times": 1, "max_times": 100 },
        });
        (MessageKind::SubTaskStart, message)
    }

    fn info(what: &str, details: Value) -> (MessageKind, Value) {
        let message = json!({ "subtask": "SomeTask", "what": what, "details": details });
        (MessageKind::SubTaskExtraInfo, message)
    }

    fn collect(
        kind: TaskType,
        messages: impl IntoIterator<Item = (MessageKind, Value)>,
    ) -> TaskDetail {
        let mut detail = TaskDetail::new(kind).unwrap();
        for (kind, details) in messages {
            let details = to_raw_value(&details).unwrap();
            detail.update(&CoreMessage { kind, details });
        }
        detail
    }

    fn series(series: u32) -> (MessageKind, Value) {
        info("FightTimes", json!({ "series": series, "sanity_cost": 36 }))
    }

    fn drops(stage: &str, drops: &[(&str, u32)]) -> (MessageKind, Value) {
        let drops: Vec<_> = drops
            .iter()
            .map(|(name, quantity)| {
                json!({
                    "itemId": format!("id-{name}"),
                    "itemName": name,
                    "quantity": quantity,
                    "dropType": "NORMAL_DROP",
                })
            })
            .collect();
        info(
            "StageDrops",
            json!({ "stars": 3, "stage": { "stageCode": stage }, "drops": drops }),
        )
    }

    fn medicine(count: u32, is_expiring: bool) -> (MessageKind, Value) {
        info(
            "UseMedicine",
            json!({ "count": count, "is_expiring": is_expiring }),
        )
    }

    fn tags(level: u32, tags: [&str; 2]) -> (MessageKind, Value) {
        info(
            "RecruitResult",
            json!({ "level": level, "tags": tags, "result": [] }),
        )
    }

    fn product(facility: &str, index: u32) -> (MessageKind, Value) {
        info(
            "ProductOfFacility",
            json!({ "facility": facility, "index": index, "product": "Product" }),
        )
    }

    fn operators(
        facility: &str,
        index: u32,
        names: &[&str],
        candidates: &[&str],
    ) -> (MessageKind, Value) {
        info(
            "CustomInfrastRoomOperators",
            json!({ "facility": facility, "index": index, "names": names, "candidates": candidates }),
        )
    }

    fn invest(count: i64) -> (MessageKind, Value) {
        info(
            "RoguelikeInvestment",
            json!({ "count": count, "total": count, "deposit": 100 }),
        )
    }

    fn settle(exp: &str) -> (MessageKind, Value) {
        info(
            "RoguelikeSettlement",
            json!({ "game_pass": false, "exp": exp }),
        )
    }

    #[test]
    fn fight() {
        let detail = collect(TaskType::Fight, [
            medicine(1, true),
            series(2),
            step("StartButton2"),
            drops("TS-9", &[("B", 2), ("A", 1)]),
            step("StoneConfirm"),
            step("StoneConfirm"),
            series(2),
            step("StartButton2"),
            drops("TS-9", &[("A", 1), ("C", 3)]),
        ]);
        assert_eq!(
            detail.to_string(),
            "Fight TS-9 × 4, sanity potions × 1 (1 expiring), Originium × 2, drops:\n\
             1. A × 1, B × 2\n\
             2. A × 1, C × 3\n\
             total drops: A × 2, B × 2, C × 3\n",
        );
    }

    #[test]
    fn fight_counts_medicine_only_after_confirmation() -> Result<()> {
        let mut detail = FightDetail::default();
        let (kind, message) = step("UseMedicine");
        detail.update(kind, "UseMedicine", &message["details"])?;
        assert_eq!(detail.medicine, 0);

        let (kind, message) = medicine(2, false);
        detail.update(kind, "UseMedicine", &message["details"])?;
        assert_eq!(detail.medicine, 2);
        Ok(())
    }

    #[test]
    fn fight_without_drops() {
        let detail = collect(TaskType::Fight, [series(1), step("AnnihilationConfirm")]);
        assert_eq!(detail.to_string(), "");

        let detail = TaskDetail::Fight(FightDetail {
            stage: Some("TS-9".to_owned()),
            times: 1,
            ..Default::default()
        });
        assert_eq!(detail.to_string(), "Fight TS-9 × 1\n");
    }

    #[test]
    fn fight_with_unrecognized_values() {
        let detail = collect(TaskType::Fight, [
            info("FightTimes", json!({ "times_finished": 0 })),
            step("StartButton2"),
            drops("", &[]),
            series(3),
            step("StartButton2"),
            drops("", &[("A", 1), ("A", 2)]),
            // MaaCore keeps the last series as well.
            info("FightTimes", json!({ "times_finished": 3 })),
            step("StartButton2"),
            drops("1-7", &[]),
        ]);
        assert_eq!(
            detail.to_string(),
            "Fight 1-7 × 7, drops:\n\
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
            step("RecruitRefreshConfirm"),
            tags(4, ["C", "D"]),
            step("RecruitConfirm"),
            tags(3, ["E", "F"]),
            step("RecruitRefreshConfirm"),
            tags(4, ["G", "H"]),
            step("RecruitConfirm"),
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
             Recruited × 2\n\
             Refreshed × 2\n",
        );

        let detail = collect(TaskType::Recruit, [
            tags(3, ["A", "B"]),
            step("RecruitConfirm"),
        ]);
        assert_eq!(
            detail.to_string(),
            "Detected tags:\n\
             1. ★★★ A, B, Recruited\n\
             Recruited × 1\n",
        );

        let detail = collect(TaskType::Recruit, [
            tags(3, ["A", "B"]),
            step("RecruitRefreshConfirm"),
            tags(4, ["C", "D"]),
        ]);
        assert_eq!(
            detail.to_string(),
            "Detected tags:\n\
             1. ★★★ A, B, Refreshed\n\
             2. ★★★★ C, D\n\
             Refreshed × 1\n",
        );
    }

    #[test]
    fn infrast() {
        let detail = collect(TaskType::Infrast, [
            operators("Office", 1, &[], &[]),
            product("Office", 1),
            product("Mfg", 0),
            product("Mfg", 1),
            operators("Mfg", 1, &["A", "B"], &["C", "D"]),
        ]);
        assert_eq!(
            detail.to_string(),
            "Factory 1: Product\n\
             Factory 2: Product, operators: A, B, candidates: C, D\n\
             Office\n",
        );

        let TaskDetail::Infrast(detail) = collect(TaskType::Infrast, [
            operators("Sauna", 1, &["A"], &[]),
            product("Trade", 1),
            product("Trade", 0),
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
    fn facility_names() {
        use Facility::*;
        for facility in [
            Control, Mfg, Trade, Power, Office, Reception, Dorm, Processing, Training, Recycle,
            Unknown,
        ] {
            let name = Value::from(facility.to_string());
            assert_eq!(Facility::deserialize(name).unwrap(), facility);
        }
    }

    #[test]
    fn roguelike() {
        let detail = collect(TaskType::Roguelike, [
            step("StartExplore"),
            invest(10),
            settle("100"),
            step("MissionFailedFlag2"),
            step("StartExplore"),
            invest(17),
            // The exploration continues after a lost battle.
            step("MissionFailedFlag"),
            invest(1),
            step("GamePass"),
            settle("200"),
            step("StartExplore"),
            step("MissionFailedFlag"),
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
            step("ExitThenAbandon"),
            step("AbandonConfirm"),
            settle("?"),
            step("MissionFailedFlag2"),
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
            step("AbandonConfirm"),
            step("MissionFailedFlag2"),
            step("StartExplore"),
        ]) else {
            panic!("not a roguelike detail");
        };
        let outcomes: Vec<_> = detail.explorations.iter().map(|e| e.outcome).collect();
        assert_eq!(outcomes, [Some(ExplorationOutcome::Abandoned), None]);
    }

    #[test]
    fn nothing_to_record() {
        assert_eq!(TaskDetail::new(TaskType::Copilot), None);
        // Irrelevant, malformed, or without anything they could refer to.
        for (kind, messages) in [
            (TaskType::Fight, vec![
                step("EndOfAction"),
                info("StageDrops", json!({ "drops": 1 })),
                (MessageKind::SubTaskError, json!({ "what": "UseMedicine" })),
                (MessageKind::SubTaskStart, json!({ "subtask": "Other" })),
                (MessageKind::SubTaskExtraInfo, json!(null)),
            ]),
            (TaskType::Recruit, vec![step("RecruitConfirm")]),
            (TaskType::Infrast, vec![product("Dorm", 0)]),
            (TaskType::Roguelike, vec![step("Stop")]),
        ] {
            let detail = collect(kind, messages);
            assert_eq!(Some(&detail), TaskDetail::new(kind).as_ref());
            assert_eq!(detail.to_string(), "");
        }
    }
}
