mod black_flow;
mod fight;
mod operators;
mod roguelike;

use std::collections::BTreeMap;

pub use black_flow::*;
pub use fight::*;
pub use operators::*;
pub use roguelike::*;
use serde::{Deserialize, Deserializer, Serialize};

use crate::{OperBox, Room, StepName, ignore};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecycledItem {
    pub item_id: String,
    pub item_name: String,
    pub quantity: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettlementReason {
    pub why: Option<String>,
}

/// Inventory quantities, including intermediate recognition results.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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
        stage: Box<Stage>,
        stars: i32,
        /// Series count read from this settlement screen.
        #[serde(skip_serializing_if = "Option::is_none")]
        cur_times: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        annihilation_weekly_process: Option<[u32; 2]>,
        drops: Vec<DropItem>,
        stats: Vec<DropStat>,
    },
    SanityBeforeStage {
        report_time: String,
        current_sanity: Option<i64>,
        max_sanity: Option<i64>,
    },
    UseMedicine {
        count: u32,
        is_expiring: bool,
        medicines: Vec<Medicine>,
    },
    StageQueueMissionCompleted {
        stage_code: String,
        stars: i32,
    },
    StageQueueStageNotFound {
        stage_code: String,
    },
    StageQueueUnableToAgent {
        stage_code: String,
    },
    #[serde(deserialize_with = "ignore")]
    AnnihilationEntryNotFound,

    EnterFacility(Room),
    ProductIncorrect {
        #[serde(flatten)]
        room: Room,
        product: String,
    },
    ProductChanged {
        #[serde(flatten)]
        room: Room,
        product: String,
    },
    ProductChangeFail(Room),
    NotEnoughStaff(Room),
    ProductOfFacility {
        #[serde(flatten)]
        room: Room,
        product: String,
    },
    CustomInfrastRoomsNotConfigured(Room),
    CustomInfrastRoomGroupsMatch {
        #[serde(flatten)]
        room: Room,
        group: String,
    },
    CustomInfrastRoomGroupsMatchFailed {
        #[serde(flatten)]
        room: Room,
        reason: String,
        groups: Option<Vec<String>>,
    },
    CustomInfrastRoomKeptUnchanged {
        #[serde(flatten)]
        room: Room,
        reason: String,
    },
    CustomInfrastRoomOperators {
        #[serde(flatten)]
        room: Room,
        names: Vec<String>,
        candidates: Vec<String>,
    },
    InfrastConfirmButton(Room),
    InfrastTrainingIdle(Room),
    InfrastTrainingTimeLeft {
        operator: String,
        skill: String,
        level: i32,
        time: String,
    },
    InfrastTrainingCompleted {
        operator: String,
        skill: String,
        level: i32,
    },
    CustomInfrastTraineeNotFound {
        #[serde(flatten)]
        room: Room,
        candidates: Vec<String>,
    },
    CustomInfrastAssistantNotFound {
        #[serde(flatten)]
        room: Room,
        candidates: Vec<String>,
        working_excluded: Option<Vec<String>>,
        low_mood_excluded: Option<Vec<String>>,
    },
    InfrastRecycleProduct {
        drops: Vec<RecycledItem>,
    },

    RecruitTagsDetected {
        tags: Vec<String>,
    },
    RecruitSpecialTag {
        tag: String,
        tags: Vec<String>,
    },
    RecruitPreservedTag {
        tag: String,
        tags: Vec<String>,
    },
    RecruitResult {
        level: u32,
        tags: Vec<String>,
        result: Vec<RecruitCombination>,
    },
    RecruitTagsSelected {
        tags: Vec<String>,
    },
    RecruitTagsRefreshed {
        count: u32,
        refresh_limit: i32,
    },
    RecruitNoPermit {
        r#continue: bool,
    },
    RecruitPermitReserved {
        current: i32,
    },
    #[serde(deserialize_with = "ignore")]
    RecruitPermitCountRecognitionFailed,

    CreditFullOnlyBuyDiscount {
        credit: i32,
    },
    #[serde(deserialize_with = "ignore")]
    SwitchThemeSkipped,
    SwitchThemeNotFound {
        theme: String,
    },
    DepotInfo(Depot),
    OperBoxInfo(OperBox),
    OperProgressDetail {
        #[serde(flatten)]
        plan: Box<ProgressPlan>,
        result: String,
        result_detail: String,
    },
    OperProgressSummary {
        finished: Vec<ProgressPlan>,
        success: i32,
        failed: i32,
        skipped: i32,
    },

    CopilotPrecheckFile {
        nav_name: String,
        filename: String,
    },
    CopilotListLoadTaskFileSuccess {
        stage_name: String,
        file_name: String,
        id: i32,
    },
    BattleFormation {
        formation: Vec<String>,
    },
    #[serde(deserialize_with = "ignore")]
    BattleFormationParseFailed,
    BattleFormationSelected {
        selected: String,
        group_name: String,
    },
    BattleFormationOperUnavailable {
        oper_name: String,
        requirement_type: String,
    },
    BattleFormationOperboxMatched {
        matched_groups: Vec<FormationMatch>,
    },
    BattleFormationOperbox1Unmatched {
        group_name: String,
        may_borrow_oper: String,
    },
    CopilotAction {
        action: String,
        target: String,
        doc: Box<str>,
        doc_color: Box<str>,
        elapsed_time: i32,
    },
    UnsupportedLevel {
        level: String,
    },
    #[serde(rename = "SSSStage")]
    SssStage {
        stage: String,
    },
    #[serde(rename = "SSSSettlement")]
    SssSettlement(Option<SettlementReason>),
    #[serde(rename = "SSSGamePass", deserialize_with = "ignore")]
    SssGamePass,
    Finished {
        filename: String,
    },

    StageInfo {
        name: String,
        size: u64,
    },
    #[serde(deserialize_with = "ignore")]
    StageInfoError,
    #[serde(deserialize_with = "ignore")]
    RoguelikeCombatEnd,
    RoguelikeInvestment {
        count: i64,
        total: i64,
        deposit: i64,
    },
    RoguelikeInvestmentReachLimit {
        limit: i32,
    },
    #[serde(deserialize_with = "ignore")]
    RoguelikeInvestmentReachFull,
    RoguelikeSettlement(Box<Settlement>),
    #[serde(deserialize_with = "ignore")]
    MonthlySquadCompleted,
    #[serde(deserialize_with = "ignore")]
    DeepExplorationCompleted,
    RoguelikeEvent {
        name: String,
        default_choose: i32,
        choose_option: i32,
    },
    RoguelikeEncounterOptions {
        options: Vec<EncounterOption>,
    },
    RoguelikeEventSelected(Box<SelectedEvent>),
    #[serde(deserialize_with = "ignore")]
    EncounterOcrError,
    RoguelikeJieGardenTargetFound {
        target_subtype: String,
    },
    BoskyPassageNode {
        node_type: String,
    },
    RoguelikeCoppersExchangeInfo {
        to_discard: String,
        to_pickup: String,
    },
    RoguelikeCoppersRecognitionError {
        recognized_name: String,
    },
    RoguelikeCollapsalParadigms {
        cur: String,
        prev: String,
        deepen_or_weaken: i32,
    },
    FoldartalGainOcrNextLevel {
        foldartal: String,
    },

    BlackFlowStrategyStarted {
        profile: String,
    },
    BlackFlowStartRun {
        status: String,
        rewards: Option<Vec<String>>,
    },
    BlackFlowMilestoneChanged {
        run_revision: u64,
        observation_id: String,
        floor: i32,
        milestone_id: String,
        status: String,
        progress: i32,
    },
    BlackFlowStrategyResult(Box<StrategyResult>),
    BlackFlowInventoryCleanup {
        status: String,
        name: Option<String>,
    },
    BlackFlowMapSummary(Box<MapSummary>),
    BlackFlowRoutingDecision(Box<RoutingDecision>),
    BlackFlowRoutingWarning(Box<RoutingWarning>),
    BlackFlowNodeResolution(Box<NodeResolution>),

    StrongholdStrategy {
        name: String,
        passed: i32,
        target: i32,
    },
    StrongholdSettlement {
        cleared: bool,
        progress: i32,
        total: i32,
        attempted: i32,
        strategy: String,
    },
    StrongholdStrategiesCompleted {
        target: i32,
    },
    AutoRaisePotentialTotal {
        total: i32,
    },
    AutoRaisePotentialProgress {
        current: i32,
        total: i32,
        has_potential: bool,
    },
    PixelPaintProgress {
        done: i32,
        total: i32,
        color: i32,
    },
    #[serde(deserialize_with = "ignore")]
    MaterialSynthesisStart,
    MaterialSynthesisMaterial {
        material: String,
        material_id: String,
        rarity: i32,
        depth: i32,
        count: i32,
    },
    MaterialSynthesisIngredient {
        material: String,
        material_id: String,
        depth: i32,
        ingredient: i32,
    },
    MaterialSynthesisIngredientUnavailable {
        material: String,
        material_id: String,
        depth: i32,
        ingredient: i32,
    },
    MaterialSynthesisOperator {
        material: String,
        material_id: String,
        reason: String,
    },
    MaterialSynthesisCraft {
        material: String,
        material_id: String,
        count: i32,
    },
    MaterialSynthesisReturn {
        material: String,
        material_id: String,
        depth: i32,
    },
    #[serde(deserialize_with = "ignore")]
    MaterialSynthesisCompleted,
    MaterialSynthesisFailed {
        result: String,
    },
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
        Missing(()),
    }
    Ok(match Reading::deserialize(d)? {
        Reading::Number(n) => Some(n),
        Reading::Text(text) => text.trim().parse().ok(),
        Reading::Missing(()) => None,
    })
}
