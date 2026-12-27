use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, de::IgnoredAny};

use crate::{OperBox, Room, ignore};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DropItem {
    pub item_id: Option<String>,
    pub item_name: String,
    pub quantity: u32,
}

#[derive(Deserialize)]
pub struct Stage {
    #[serde(rename = "stageCode")]
    pub code: Option<String>,
}

#[derive(Deserialize)]
pub struct SettlementReason {
    pub why: Option<String>,
}

/// An experience reading from OCR.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Experience {
    Number(i64),
    Text(String),
    Unreadable(IgnoredAny),
}

/// Additional information reported during a subtask, tagged by `what`.
#[derive(Deserialize)]
#[serde(tag = "what", content = "details")]
pub enum ExtraInfo {
    AccountSwitch {
        account_name: String,
    },
    FightTimes {
        series: u32,
    },
    StageDrops {
        stage: Option<Stage>,
        drops: Vec<DropItem>,
    },
    SanityBeforeStage {
        current_sanity: i64,
        max_sanity: i64,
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
        exp: Option<Experience>,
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
    DepotInfo {
        done: bool,
        #[serde(deserialize_with = "depot_data")]
        data: BTreeMap<String, u64>,
    },
    OperBoxInfo(OperBox),
    #[serde(other, deserialize_with = "ignore")]
    Unknown,
}

// MaaCore embeds the inventory as a JSON string inside the callback.
fn depot_data<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, u64>, D::Error> {
    let data = String::deserialize(d)?;
    serde_json::from_str(&data).map_err(serde::de::Error::custom)
}
