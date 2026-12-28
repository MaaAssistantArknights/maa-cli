use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settlement {
    pub game_pass: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub floor: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combat: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recruit: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boss: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emergency: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(default, deserialize_with = "super::experience")]
    pub exp: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncounterOption {
    pub enabled: bool,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectedEvent {
    pub name: String,
    pub option_num: i64,
    pub choose_option: i64,
    pub option_text: String,
    pub rule_id: String,
    pub rule_description: String,
    pub used_fallback: bool,
}
