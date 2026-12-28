use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage {
    #[serde(rename = "stageCode")]
    pub code: String,
    #[serde(rename = "stageId", skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DropItem {
    pub item_id: String,
    pub item_name: String,
    pub quantity: u32,
    pub drop_type: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DropStat {
    pub item_id: String,
    pub item_name: String,
    pub quantity: u32,
    pub add_quantity: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Medicine {
    pub r#use: u32,
    pub inventory: u32,
    pub expire_days: i32,
}
