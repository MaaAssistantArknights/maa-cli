use serde::{Deserialize, Serialize};

/// A subtask error. Copilot can report an error before a subtask exists.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubTaskError {
    pub what: Option<Failure>,
    pub details: Option<ErrorDetails>,
    pub subtask: Option<SubTask>,
}

/// Task names missing from the loaded resources.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorDetails {
    pub tasks: Option<Vec<String>>,
}

/// Error categories reported in `what`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Failure {
    CopilotFileReadError,
    UnknownTask,
    #[serde(untagged)]
    Unknown(String),
}

/// A subtask identified by MaaCore's `subtask` field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubTask {
    ProcessTask,
    StartGameTask,
    AutoRecruitTask,
    RecognizeDrops,
    ReportToPenguinStats,
    ReportToYituliu,
    CheckStageValid,
    #[serde(untagged)]
    Unknown(String),
}

/// An observation at the start of a MaaCore process step.
/// The aliases are input names. Worker and daemon messages use the semantic names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    #[serde(alias = "OfflineConfirm")]
    OfflinePrompt,
    #[serde(alias = "OfflineConfirmAfterBattle")]
    OfflinePromptAfterBattle,
    #[serde(alias = "StartButton2", alias = "AnnihilationConfirm")]
    BattleStarted,
    #[serde(alias = "EndOfAction", alias = "EndOfActionAnnihilation")]
    BattleSettled,
    #[serde(alias = "StoneConfirm")]
    StoneUsed,
    #[serde(alias = "AbandonAction")]
    AutoDeployFailed,
    #[serde(alias = "RecruitRefreshConfirm")]
    TagsRefreshed,
    #[serde(alias = "RecruitConfirm")]
    Recruited,
    #[serde(alias = "InfrastDormDoubleConfirmButton")]
    DormAssignmentConfirmed,
    #[serde(alias = "StartExplore")]
    ExplorationStarted,
    #[serde(alias = "ExitThenAbandon")]
    ExplorationAbandoned,
    #[serde(alias = "AbandonConfirm")]
    AbandonmentConfirmed,
    #[serde(alias = "ExitThenConfirm")]
    ExplorationExited,
    #[serde(alias = "GamePass")]
    ExplorationPassed,
    #[serde(alias = "MissionFailedFlag2")]
    ExplorationFailed,
    #[serde(alias = "MissionCompletedFlag")]
    MissionCompleted,
    #[serde(alias = "MissionFailedFlag")]
    MissionFailed,
    #[serde(alias = "StageTraderEnter")]
    TraderEntered,
    #[serde(alias = "StageSafeHouseEnter")]
    SafeHouseEntered,
    #[serde(alias = "StageCombatDpsEnter", alias = "StageCombatOpsEnter")]
    CombatEntered,
    #[serde(alias = "StageEmergencyDps", alias = "StageEmergencyOps")]
    EmergencyEntered,
    #[serde(alias = "StageDreadfulFoe-5Enter", alias = "StageDreadfulFoe")]
    BossEntered,
    #[serde(alias = "StageTraderInvestSystemFull")]
    InvestmentFull,
    #[serde(alias = "StageTraderSpecialShoppingAfterRefresh")]
    SpecialItemBought,
    #[serde(alias = "BattleStartAll")]
    MissionStarted,
    #[serde(untagged)]
    Unknown(String),
}
