use serde::Deserialize;

/// A subtask error. Copilot can report an error before a subtask exists.
#[derive(Deserialize)]
pub struct SubTaskError {
    pub what: Option<Failure>,
    pub subtask: Option<SubTask>,
}

/// Error categories reported in `what`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Failure {
    CopilotFileReadError,
    #[serde(other)]
    Unknown,
}

/// A subtask identified by MaaCore's `subtask` field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum SubTask {
    ProcessTask,
    StartGameTask,
    AutoRecruitTask,
    RecognizeDrops,
    ReportToPenguinStats,
    CheckStageValid,
    #[serde(other)]
    Unknown,
}

/// Start of a subtask, with optional process step details.
#[derive(Deserialize)]
pub struct SubTaskStart {
    pub subtask: Option<SubTask>,
    pub details: Option<Step>,
}

#[derive(Deserialize)]
pub struct Step {
    pub task: Option<StepName>,
    pub exec_times: Option<u32>,
}

/// A process step as named in `details.task`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum StepName {
    OfflineConfirm,
    OfflineConfirmAfterBattle,
    AnnihilationConfirm,
    StartButton2,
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
    #[serde(other)]
    Unknown,
}
