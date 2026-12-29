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

/// Start, completion or cancellation of a subtask.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubTaskInfo {
    pub subtask: Option<SubTask>,
    pub details: Option<Step>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub task: Option<StepName>,
    pub exec_times: Option<u32>,
    pub max_times: Option<i64>,
}

/// A process step as named in `details.task`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepName {
    OfflineConfirm,
    OfflineConfirmAfterBattle,
    AnnihilationConfirm,
    StartButton2,
    EndOfAction,
    EndOfActionAnnihilation,
    UseMedicine,
    StoneConfirm,
    AbandonAction,
    RecruitRefreshConfirm,
    RecruitConfirm,
    InfrastDormDoubleConfirmButton,
    StartExplore,
    ExitThenAbandon,
    AbandonConfirm,
    ExitThenConfirm,
    GamePass,
    MissionFailedFlag2,
    MissionCompletedFlag,
    MissionFailedFlag,
    StageTraderEnter,
    StageSafeHouseEnter,
    StageCombatDpsEnter,
    StageCombatOpsEnter,
    StageEmergencyDps,
    StageEmergencyOps,
    #[serde(rename = "StageDreadfulFoe-5Enter")]
    StageDreadfulFoe5Enter,
    StageDreadfulFoe,
    StageTraderInvestSystemFull,
    StageTraderSpecialShoppingAfterRefresh,
    BattleStartAll,
    #[serde(untagged)]
    Unknown(String),
}
