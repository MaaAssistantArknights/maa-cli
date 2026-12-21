use std::fmt;

use maa_types::MessageKind;
use serde::{Deserialize, Serialize};
use serde_json::{Result, Value};

/// What a task has done so far.
///
/// It is displayed as the lines that belong to the task in the summary of `maa run`, each ending
/// with a line break, or as nothing if there is nothing to tell yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TaskDetail {
    Fight(FightDetail),
    Recruit(RecruitDetail),
    Infrast(InfrastDetail),
    Roguelike(RoguelikeDetail),
}

impl TaskDetail {
    fn empty(task_chain: &str) -> Option<Self> {
        match task_chain {
            "Fight" => Some(Self::Fight(FightDetail::default())),
            "Recruit" => Some(Self::Recruit(RecruitDetail::default())),
            "Infrast" => Some(Self::Infrast(InfrastDetail::default())),
            "Roguelike" => Some(Self::Roguelike(RoguelikeDetail::default())),
            _ => None,
        }
    }

    /// Update the detail of a task with one of its callbacks. Returns whether it was updated.
    ///
    /// The detail stays `None` until there is something to record.
    pub(crate) fn update(detail: &mut Option<Self>, kind: MessageKind, message: &Value) -> bool {
        let details = &message["details"];
        let step = match kind {
            MessageKind::SubTaskStart if message["subtask"] == "ProcessTask" => &details["task"],
            MessageKind::SubTaskExtraInfo => &message["what"],
            _ => return false,
        };
        let (Some(task_chain), Some(step)) = (message["taskchain"].as_str(), step.as_str()) else {
            return false;
        };

        let mut empty = Self::empty(task_chain);
        let result = match detail.as_mut().or(empty.as_mut()) {
            Some(Self::Fight(detail)) => detail.update(step, details),
            Some(Self::Recruit(detail)) => detail.update(step, details),
            Some(Self::Infrast(detail)) => detail.update(step, details),
            Some(Self::Roguelike(detail)) => detail.update(step, details),
            None => return false,
        };
        let updated = result.unwrap_or_else(|error| {
            log::debug!("Unexpected content of {step}: {error}");
            false
        });
        if updated && detail.is_none() {
            *detail = empty;
        }
        updated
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FightDetail {
    /// The first stage whose drops were recognized.
    pub stage: Option<String>,
    /// Battles started. An operation in series counts as several battles.
    pub times: u32,
    /// Battles of one operation, as currently selected in the game.
    pub series: u32,
    /// Sanity potions used, including the expiring ones.
    pub medicine: u32,
    pub expiring_medicine: u32,
    /// Originium used.
    pub stone: u32,
    /// The drops of each operation. Those that could not be recognized are missing.
    pub drops: Vec<Vec<ItemDrop>>,
    pub total_drops: Vec<ItemDrop>,
}

/// An item, which appears only once in a list. The lists are sorted by name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemDrop {
    pub id: String,
    /// In the language of the game client.
    pub name: String,
    pub count: u32,
}

impl FightDetail {
    fn update(&mut self, step: &str, details: &Value) -> Result<bool> {
        #[derive(Deserialize)]
        struct FightTimes {
            /// Missing if MaaCore could not recognize it.
            series: Option<u32>,
        }

        #[derive(Deserialize)]
        struct StoneConfirm {
            exec_times: u32,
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
                let Some(series) = FightTimes::deserialize(details)?.series else {
                    return Ok(false);
                };
                self.series = series;
            }
            "StartButton2" | "AnnihilationConfirm" => self.times += self.series,
            "StoneConfirm" => self.stone = StoneConfirm::deserialize(details)?.exec_times,
            "UseMedicine" => {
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
            _ => return Ok(false),
        }
        Ok(true)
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
            write!(f, " {} times", self.times)?;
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RecruitDetail {
    /// In the order of detection. Refreshing the tags of a slot adds another entry.
    pub detected: Vec<DetectedTags>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DetectedTags {
    pub tags: Vec<String>,
    /// The rarity guaranteed by the best combination of the tags.
    pub level: u32,
    /// `None` if the slot was left as it is.
    pub action: Option<RecruitAction>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecruitAction {
    Refreshed,
    Recruited,
}

impl RecruitDetail {
    fn update(&mut self, step: &str, details: &Value) -> Result<bool> {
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
                return Ok(true);
            }
            "RecruitRefreshConfirm" => RecruitAction::Refreshed,
            "RecruitConfirm" => RecruitAction::Recruited,
            _ => return Ok(false),
        };
        let Some(last) = self.detected.last_mut() else {
            return Ok(false);
        };
        last.action = Some(action);
        Ok(true)
    }

    fn count(&self, action: RecruitAction) -> usize {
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InfrastDetail {
    /// The rooms with a known product or known operators, sorted by facility and index.
    pub rooms: Vec<InfrastRoom>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InfrastRoom {
    pub facility: Facility,
    /// The number of the room among those of the same facility, starting from 0.
    pub index: u32,
    /// Only known for factories and trading posts.
    pub product: Option<String>,
    /// The operators that a custom plan assigns to the room. MaaCore does not report the ones it
    /// chooses itself.
    pub operators: Vec<String>,
    /// The operators from which a custom plan fills the remaining places.
    pub candidates: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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
    #[serde(other)]
    Unknown,
}

impl InfrastDetail {
    fn update(&mut self, step: &str, details: &Value) -> Result<bool> {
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
                if !matches!(room.facility, Facility::Mfg | Facility::Trade) {
                    return Ok(false);
                }
                self.room(room.facility, room.index).product = Some(room.product);
            }
            "CustomInfrastRoomOperators" => {
                let assigned = CustomInfrastRoomOperators::deserialize(details)?;
                let room = self.room(assigned.facility, assigned.index);
                room.operators = assigned.names;
                room.candidates = assigned.candidates;
            }
            _ => return Ok(false),
        }
        Ok(true)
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
            Self::Unknown => "Unknown",
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoguelikeDetail {
    pub explorations: Vec<Exploration>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Exploration {
    /// `None` while it continues, or if the task ended before it.
    pub outcome: Option<ExplorationOutcome>,
    /// Originium ingots invested. `None` if there was no investment.
    pub invested: Option<i64>,
    /// `None` if MaaCore did not report it, which it only does in some modes.
    pub exp: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExplorationOutcome {
    Passed,
    Failed,
    Abandoned,
}

impl RoguelikeDetail {
    fn update(&mut self, step: &str, details: &Value) -> Result<bool> {
        #[derive(Deserialize)]
        struct RoguelikeInvestment {
            count: i64,
        }

        #[derive(Deserialize)]
        struct RoguelikeSettlement {
            /// The recognized text, unlike the other numbers. Missing if there was none.
            exp: Option<String>,
        }

        if step == "StartExplore" {
            self.explorations.push(Exploration::default());
            return Ok(true);
        }
        let Some(current) = self.explorations.last_mut() else {
            return Ok(false);
        };
        match step {
            "GamePass" => current.outcome = Some(ExplorationOutcome::Passed),
            // The exploration may continue after a lost battle. Its outcome is replaced then.
            "MissionFailedFlag" => current.outcome = Some(ExplorationOutcome::Failed),
            "ExitThenAbandon" => current.outcome = Some(ExplorationOutcome::Abandoned),
            "RoguelikeInvestment" => {
                let count = RoguelikeInvestment::deserialize(details)?.count;
                *current.invested.get_or_insert_default() += count;
            }
            "RoguelikeSettlement" => {
                let exp = RoguelikeSettlement::deserialize(details)?.exp;
                current.exp = exp.and_then(|exp| exp.trim().parse().ok());
            }
            _ => return Ok(false),
        }
        Ok(true)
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
                write!(f, ", invest {invested} originium ingotes")?;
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
        writeln!(f, "Total invest {invested} originium ingotes")?;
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
    use serde_json::json;

    use super::*;

    /// The callback when MaaCore starts a step of a task chain.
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
        task_chain: &str,
        callbacks: impl IntoIterator<Item = (MessageKind, Value)>,
    ) -> Option<TaskDetail> {
        let mut detail = None;
        for (kind, mut message) in callbacks {
            message["taskchain"] = task_chain.into();
            TaskDetail::update(&mut detail, kind, &message);
        }
        let json = serde_json::to_value(&detail).unwrap();
        assert_eq!(
            serde_json::from_value::<Option<TaskDetail>>(json).unwrap(),
            detail
        );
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

    fn operators(facility: &str, names: &[&str], candidates: &[&str]) -> (MessageKind, Value) {
        info(
            "CustomInfrastRoomOperators",
            json!({ "facility": facility, "index": 1, "names": names, "candidates": candidates }),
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
        let detail = collect("Fight", [
            medicine(1, true),
            series(2),
            step("StartButton2"),
            drops("TS-9", &[("B", 2), ("A", 1)]),
            step("StoneConfirm"),
            series(2),
            step("StartButton2"),
            drops("TS-9", &[("A", 1), ("C", 3)]),
        ])
        .unwrap();
        assert_eq!(
            detail.to_string(),
            "Fight TS-9 4 times, used 1 medicine (1 expiring), used 1 stone, drops:\n\
             1. A × 1, B × 2\n\
             2. A × 1, C × 3\n\
             total drops: A × 2, B × 2, C × 3\n",
        );

        let json = serde_json::to_value(detail).unwrap();
        assert_eq!(
            json,
            json!({ "Fight": {
                "stage": "TS-9",
                "times": 4,
                "series": 2,
                "medicine": 1,
                "expiring_medicine": 1,
                "stone": 1,
                "drops": [
                    [
                        { "id": "id-A", "name": "A", "count": 1 },
                        { "id": "id-B", "name": "B", "count": 2 },
                    ],
                    [
                        { "id": "id-A", "name": "A", "count": 1 },
                        { "id": "id-C", "name": "C", "count": 3 },
                    ],
                ],
                "total_drops": [
                    { "id": "id-A", "name": "A", "count": 2 },
                    { "id": "id-B", "name": "B", "count": 2 },
                    { "id": "id-C", "name": "C", "count": 3 },
                ],
            }})
        );
    }

    #[test]
    fn fight_without_drops() {
        let detail = collect("Fight", [series(1), step("AnnihilationConfirm")]).unwrap();
        assert_eq!(detail.to_string(), "");

        let detail = TaskDetail::Fight(FightDetail {
            stage: Some("TS-9".to_owned()),
            times: 1,
            ..Default::default()
        });
        assert_eq!(detail.to_string(), "Fight TS-9 1 times\n");
    }

    #[test]
    fn fight_with_unrecognized_values() {
        let detail = collect("Fight", [
            series(3),
            step("StartButton2"),
            drops("", &[("A", 1), ("A", 2)]),
            // MaaCore keeps the last series as well.
            info("FightTimes", json!({ "times_finished": 3 })),
            step("StartButton2"),
            drops("1-7", &[]),
        ])
        .unwrap();
        assert_eq!(
            detail.to_string(),
            "Fight 1-7 6 times, drops:\n\
             1. A × 3\n\
             2.\n\
             total drops: A × 3\n",
        );
    }

    #[test]
    fn recruit() {
        let detail = collect("Recruit", [
            tags(3, ["A", "B"]),
            step("RecruitRefreshConfirm"),
            tags(4, ["C", "D"]),
            step("RecruitConfirm"),
            tags(3, ["E", "F"]),
            step("RecruitRefreshConfirm"),
            tags(4, ["G", "H"]),
            step("RecruitConfirm"),
            tags(5, ["I", "J"]),
        ])
        .unwrap();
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

        let detail = collect("Recruit", [tags(3, ["A", "B"]), step("RecruitConfirm")]).unwrap();
        assert_eq!(
            detail.to_string(),
            "Detected tags:\n\
             1. ★★★ A, B, Recruited\n\
             Recruited 1 times\n",
        );

        let detail = collect("Recruit", [
            tags(3, ["A", "B"]),
            step("RecruitRefreshConfirm"),
            tags(4, ["C", "D"]),
        ])
        .unwrap();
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
        let detail = collect("Infrast", [
            operators("Office", &[], &[]),
            product("Office", 1),
            product("Mfg", 1),
            operators("Mfg", &["A", "B"], &["C", "D"]),
        ])
        .unwrap();
        assert_eq!(
            detail.to_string(),
            "Mfg(Product) with operators: A, B, [C, D]\n\
             Office with operators: unknown\n",
        );

        let TaskDetail::Infrast(detail) = collect("Infrast", [
            operators("Sauna", &["A"], &[]),
            product("Trade", 1),
            product("Trade", 0),
        ])
        .unwrap() else {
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
            Control, Mfg, Trade, Power, Office, Reception, Dorm, Processing, Training, Unknown,
        ] {
            assert_eq!(
                serde_json::to_value(facility).unwrap(),
                facility.to_string()
            );
        }
    }

    #[test]
    fn roguelike() {
        let detail = collect("Roguelike", [
            step("StartExplore"),
            invest(10),
            step("MissionFailedFlag"),
            settle("100"),
            step("StartExplore"),
            invest(17),
            // The exploration continues after a lost battle.
            step("MissionFailedFlag"),
            invest(1),
            step("GamePass"),
            settle("200"),
            step("StartExplore"),
        ])
        .unwrap();
        assert_eq!(
            detail.to_string(),
            "Explorations:\n\
             1. Failed, invest 10 originium ingotes, gained 100 exp;\n\
             2. Passed, invest 18 originium ingotes, gained 200 exp;\n\
             3. Unknown;\n\
             Summary:\n\
             Passed 1, Failed 1, Unknown 1\n\
             Total invest 28 originium ingotes\n\
             Total gained 300 exp\n",
        );

        let detail = collect("Roguelike", [
            step("StartExplore"),
            step("ExitThenAbandon"),
            settle("?"),
        ])
        .unwrap();
        assert_eq!(
            detail.to_string(),
            "Explorations:\n\
             1. Abandoned;\n\
             Summary:\n\
             Abandoned 1\n\
             Total invest 0 originium ingotes\n\
             Total gained 0 exp\n",
        );
    }

    #[test]
    fn nothing_to_record() {
        // Not collected for this type of task
        assert_eq!(collect("Copilot", [medicine(1, false)]), None);
        // Irrelevant, malformed, or without anything they could refer to
        assert_eq!(
            collect("Fight", [
                step("EndOfAction"),
                info("StageDrops", json!({ "drops": 1 })),
                (MessageKind::SubTaskError, json!({ "what": "UseMedicine" })),
                (MessageKind::SubTaskExtraInfo, json!(null)),
            ]),
            None
        );
        assert_eq!(collect("Recruit", [step("RecruitConfirm")]), None);
        assert_eq!(collect("Infrast", [product("Dorm", 0)]), None);
        assert_eq!(collect("Roguelike", [invest(1), step("GamePass")]), None);
    }
}
