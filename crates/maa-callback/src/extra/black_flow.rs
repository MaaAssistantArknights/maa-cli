use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrategyResult {
    pub profile: String,
    pub outcome: String,
    pub termination_reason: String,
    pub cultivated_animals: i32,
    pub succeeded: bool,
    pub next_action: String,
    pub cultivation_target: String,
    pub cultivated_animal_types: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapSummary {
    pub run_revision: u64,
    pub supplemented_exits: Vec<[i32; 2]>,
    pub source: String,
    pub observation_id: String,
    pub rows: i32,
    pub columns: i32,
    pub map_revision: u64,
    pub floor: i32,
    pub floor_from_ocr: bool,
    pub current_node: u64,
    pub node_count: u64,
    pub confirmed_edge_count: u64,
    pub forced_edge_count: u64,
    pub unclassified_count: u64,
    pub screenshot_us: i64,
    pub recognition_us: i64,
    pub attempt_count: i32,
    pub retry_count: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_node: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutingWarning {
    pub run_revision: u64,
    pub observation_id: String,
    pub decision_id: String,
    pub transaction_id: String,
    pub map_revision: u64,
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutingDecision {
    pub run_revision: u64,
    pub observation_id: String,
    pub decision_id: String,
    pub profile: String,
    pub transaction_id: String,
    pub map_revision: u64,
    pub floor: i32,
    pub source: u64,
    pub target: u64,
    pub landing: u64,
    pub node_name: String,
    pub node_type: String,
    pub movement: String,
    pub path_edge_count: u64,
    pub predicted_cost: i32,
    pub exact_cost: i32,
    pub action_points_before: i32,
    pub action_points_after: i32,
    pub safe_requirement: i32,
    pub safety_margin: i32,
    pub reason_category: String,
    pub decisive_rule_id: String,
    pub decisive_metric: String,
    pub decisive_milestone_ids: Vec<String>,
    pub forgone_milestone_ids: Vec<String>,
    pub total_candidates: u64,
    pub eligible_candidates: u64,
    pub rejection_counts: BTreeMap<String, u64>,
    pub released_reserve_ids: Vec<String>,
    pub runners_up: Vec<RunnerUp>,
    pub planned_milestone_progress: BTreeMap<String, i32>,
    pub uses_inferred_edge: bool,
    pub confirmed_state_count: i64,
    pub relaxed_state_count: i64,
    pub route_search_expansions: i64,
    pub route_search_time_exhausted: bool,
    pub route_search_expansions_exhausted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub planned_route_steps: Option<Vec<RouteStep>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunnerUp {
    pub action_id: String,
    pub target: u64,
    pub node_type: String,
    pub predicted_cost: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteStep {
    pub action_id: String,
    pub movement: String,
    pub source: Node,
    pub target: Node,
    pub landing: Node,
    pub path: Vec<Node>,
    pub action_point_requirement: i32,
    pub action_points_before: i32,
    pub action_point_cost: i32,
    pub action_point_gain: i32,
    pub action_points_after: i32,
    pub uses_processing_item: bool,
    pub uses_inferred_edge: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeResolution {
    pub run_revision: u64,
    pub observation_id: String,
    pub decision_id: String,
    pub transaction_id: String,
    pub page_revision: u64,
    pub floor: i32,
    pub node: u64,
    pub event_name: String,
    pub node_type: String,
    pub progress: String,
    pub repeatable: bool,
    pub becomes_empty: bool,
}
