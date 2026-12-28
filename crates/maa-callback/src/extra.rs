use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, de::IgnoredAny};

use crate::{OperBox, Room, StepName, ignore};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DropItem {
    pub item_id: Option<String>,
    pub item_name: String,
    pub quantity: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage {
    #[serde(rename = "stageCode")]
    pub code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettlementReason {
    pub why: Option<String>,
}

/// Inventory quantities, including intermediate recognition results.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Depot {
    pub done: bool,
    #[serde(deserialize_with = "depot_data")]
    pub data: BTreeMap<String, u64>,
}

/// Additional information reported during a subtask, tagged by `what`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "what", content = "details")]
pub enum ExtraInfo {
    ExceededLimit {
        task: StepName,
        exec_times: i64,
        max_times: i64,
    },
    AccountSwitch {
        account_name: String,
    },
    /// MaaCore can report the limit or an OCR failure before it reads the series.
    FightTimes {
        times_finished: Option<u32>,
        finished: Option<bool>,
        series: Option<u32>,
        sanity_cost: Option<u32>,
    },
    StageDrops {
        stage: Option<Stage>,
        drops: Vec<DropItem>,
    },
    /// Only the report time is available when sanity recognition fails.
    SanityBeforeStage {
        report_time: Option<String>,
        current_sanity: Option<i64>,
        max_sanity: Option<i64>,
    },
    UseMedicine {
        count: u32,
        is_expiring: bool,
    },
    EnterFacility(Room),
    #[serde(deserialize_with = "ignore")]
    ProductIncorrect,
    #[serde(deserialize_with = "ignore")]
    ProductUnknown,
    #[serde(deserialize_with = "ignore")]
    ProductChanged,
    #[serde(deserialize_with = "ignore")]
    NotEnoughStaff,
    ProductOfFacility {
        #[serde(flatten)]
        room: Option<Room>,
        product: String,
    },
    CustomInfrastRoomOperators {
        #[serde(flatten)]
        room: Option<Room>,
        names: Vec<String>,
        candidates: Option<Vec<String>>,
    },
    RecruitRobotTag {
        tag: String,
    },
    RecruitSpecialTag {
        tag: String,
    },
    RecruitResult {
        level: u32,
        tags: Vec<String>,
    },
    RecruitTagsSelected {
        tags: Vec<String>,
    },
    RecruitTagsRefreshed {
        count: u32,
    },
    StageInfo {
        name: String,
    },
    #[serde(deserialize_with = "ignore")]
    StageInfoError,
    RoguelikeInvestment {
        count: i64,
        total: Option<i64>,
        deposit: Option<i64>,
    },
    RoguelikeSettlement {
        #[serde(default, deserialize_with = "experience")]
        exp: Option<i64>,
    },
    BattleFormation {
        formation: Vec<String>,
    },
    BattleFormationSelected {
        selected: String,
    },
    CopilotAction {
        action: String,
        target: String,
    },
    #[serde(rename = "SSSStage")]
    SssStage {
        stage: String,
    },
    #[serde(rename = "SSSSettlement")]
    SssSettlement(Option<SettlementReason>),
    #[serde(rename = "SSSGamePass", deserialize_with = "ignore")]
    SssGamePass,
    #[serde(deserialize_with = "ignore")]
    UnsupportedLevel,
    DepotInfo(Depot),
    OperBoxInfo(OperBox),
    #[serde(other, deserialize_with = "ignore")]
    Unknown,
}

// MaaCore embeds the inventory as a JSON string inside the callback.
fn depot_data<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, u64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Inventory {
        Encoded(String),
        Items(BTreeMap<String, u64>),
    }
    match Inventory::deserialize(d)? {
        Inventory::Encoded(text) => serde_json::from_str(&text).map_err(serde::de::Error::custom),
        Inventory::Items(items) => Ok(items),
    }
}

// OCR can report a number, text or no reading.
fn experience<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Reading {
        Number(i64),
        Text(String),
        Unreadable(IgnoredAny),
    }
    Ok(match Reading::deserialize(d)? {
        Reading::Number(n) => Some(n),
        Reading::Text(text) => text.trim().parse().ok(),
        Reading::Unreadable(_) => None,
    })
}
