use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecruitCombination {
    pub tags: Vec<String>,
    pub opers: Vec<RecruitOperator>,
    pub level: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecruitOperator {
    pub name: String,
    pub id: String,
    pub level: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormationMatch {
    pub group_name: String,
    pub oper_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressPlan {
    pub role: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elite: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_level: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_mastery: Option<[i32; 3]>,
}
