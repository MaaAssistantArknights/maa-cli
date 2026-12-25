use std::iter;

use maa_task_params::{InputType, ParamsTemplate};
use maa_types::TaskType;
use serde_json::Value;

/// The type of a parameter in MaaCore.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
    Bool,
    Int,
    Number,
    String,
    Ints,
    Strings,
    /// An object with integers, such as the quantities of items.
    IntMap,
    /// An array whose items are not checked.
    Array,
    /// An object whose fields are not checked.
    Object,
}

/// Returns the parameters that MaaCore v6.23.5 reads, except those set by the profile.
pub(crate) fn known(kind: TaskType) -> impl Iterator<Item = (&'static str, Kind)> {
    use Kind::*;

    let params: &[_] = match kind {
        TaskType::StartUp => &[("start_game_enabled", Bool)],
        TaskType::CloseDown | TaskType::Depot | TaskType::OperBox => &[],
        TaskType::Fight => &[
            ("stage", String),
            ("medicine", Int),
            ("medicine_expire_days", Int),
            ("expiring_medicine", Int),
            ("stone", Int),
            ("times", Int),
            ("series", Int),
            ("drops", IntMap),
            ("DrGrandet", Bool),
        ],
        TaskType::Recruit => &[
            ("refresh", Bool),
            ("force_refresh", Bool),
            ("select", Ints),
            ("confirm", Ints),
            ("level3_recruitment_permit_reserve", Int),
            ("first_tags", Strings),
            ("extra_tags_mode", Int),
            ("times", Int),
            ("set_time", Bool),
            ("expedite", Bool),
            ("expedite_times", Int),
            ("skip_robot", Bool),
            ("preserve_tags", Strings),
            ("recruitment_time", IntMap),
        ],
        TaskType::Infrast => &[
            ("mode", Int),
            ("facility", Strings),
            ("drones", String),
            ("threshold", Number),
            ("replenish", Bool),
            ("dorm_notstationed_enabled", Bool),
            ("dorm_trust_enabled", Bool),
            ("fiammetta_targets", Strings),
            ("fiammetta_recovery_enabled", Bool),
            ("use_pinus_sylvestris", Bool),
            ("use_perception_information", Bool),
            ("use_worldly_plight", Bool),
            ("use_abyssal_hunter", Bool),
            ("reception_message_board", Bool),
            ("reception_clue_exchange", Bool),
            ("reception_send_clue", Bool),
            ("filename", String),
            ("plan_index", Int),
            ("continue_training", Bool),
        ],
        TaskType::Mall => &[
            ("visit_friends", Bool),
            ("shopping", Bool),
            ("buy_first", Strings),
            ("blacklist", Strings),
            ("force_shopping_if_credit_full", Bool),
            ("only_buy_discount", Bool),
            ("reserve_max_credit", Bool),
            ("credit_fight", Bool),
            ("formation_index", Int),
        ],
        TaskType::Award => &[
            ("award", Bool),
            ("mail", Bool),
            ("recruit", Bool),
            ("orundum", Bool),
            ("mining", Bool),
            ("specialaccess", Bool),
            ("signinevent", Bool),
        ],
        TaskType::Roguelike => &[
            ("theme", String),
            ("mode", Int),
            ("squad", String),
            ("roles", String),
            ("core_char", String),
            ("core_char_list", Array),
            ("use_support", Bool),
            ("use_nonfriend_support", Bool),
            ("starts_count", Int),
            ("difficulty", Int),
            ("stop_at_final_boss", Bool),
            ("stop_at_max_level", Bool),
            ("investment_enabled", Bool),
            ("investments_count", Int),
            ("stop_when_investment_full", Bool),
            ("investment_with_more_score", Bool),
            ("start_with_elite_two", Bool),
            ("only_start_with_elite_two", Bool),
            ("refresh_trader_with_dice", Bool),
            ("first_floor_foldartal", String),
            ("start_foldartal_list", Strings),
            ("collectible_mode_start_list", Object),
            ("use_foldartal", Bool),
            ("check_collapsal_paradigms", Bool),
            ("double_check_collapsal_paradigms", Bool),
            ("expected_collapsal_paradigms", Strings),
            ("monthly_squad_auto_iterate", Bool),
            ("monthly_squad_check_comms", Bool),
            ("deep_exploration_auto_iterate", Bool),
            ("collectible_mode_shopping", Bool),
            ("collectible_mode_squad", String),
            ("collectible_mode_roles", String),
            ("collectible_mode_core_char_list", Array),
            ("start_with_seed", String),
            ("blackflow_strategy", String),
            ("blackflow_cultivation_target", String),
            ("blackflow_start_animals", Strings),
            ("blackflow_start_rewards", Int),
            ("blackflow_start_utopia", Bool),
            ("blackflow_start_reward_priority", Strings),
            ("blackflow_diagnostics", String),
            ("blackflow_diagnostic_image_limit", Int),
            ("find_playTime_target", Int),
        ],
        TaskType::Copilot => &[
            ("filename", String),
            ("copilot_list", Array),
            ("loop_times", Int),
            ("use_sanity_potion", Bool),
            ("formation", Bool),
            ("formation_index", Int),
            ("user_additional", Array),
            ("add_trust", Bool),
            ("ignore_requirements", Bool),
            ("support_unit_usage", Int),
            ("support_unit_name", String),
            ("operbox_data_path", String),
        ],
        TaskType::SSSCopilot => &[("filename", String), ("loop_times", Int)],
        TaskType::ParadoxCopilot => &[("filename", String), ("list", Array)],
        TaskType::Reclamation => &[
            ("theme", String),
            ("mode", Int),
            ("tools_to_craft", Strings),
            ("clear_store", Bool),
            ("increment_mode", Int),
            ("num_craft_batches", Int),
        ],
        TaskType::Custom => &[("task_names", Strings), ("params", Object)],
        TaskType::SingleStep => &[("type", String), ("subtype", String), ("details", Object)],
        TaskType::VideoRecognition => &[("filename", String)],
        TaskType::SwitchTheme => &[("themes", Strings)],
        TaskType::OperProgress => &[("plans", Array)],
        TaskType::StrongholdProtocol => &[
            ("mode", String),
            ("theme", String),
            ("target", Int),
            ("runs", Int),
            ("attempts", Int),
        ],
    };
    iter::once(("enable", Bool)).chain(params.iter().copied())
}

/// Returns the parameters that the type of task does not have.
///
/// Fails if a parameter has the wrong type. MaaCore would use its default instead, for example
/// fight without a limit if `times` is a string.
pub(super) fn check(kind: TaskType, template: &ParamsTemplate) -> Result<Vec<String>, String> {
    let mut unknown = Vec::new();
    let mut check = |name: &str, is_valid: &dyn Fn(Kind) -> bool| {
        match known(kind).find(|(known, _)| *known == name) {
            Some((_, expected)) if is_valid(expected) => {}
            Some((_, expected)) => return Err(format!("`{name}` must be {}", expected.describe())),
            None => unknown.push(name.to_owned()),
        }
        Ok(())
    };
    for (name, value) in template.params() {
        check(name, &|kind| kind.accepts(value))?;
    }
    for (name, input) in template.inputs() {
        check(name, &|kind| kind.answers().contains(&input.answer_type()))?;
    }
    Ok(unknown)
}

impl Kind {
    fn accepts(self, value: &Value) -> bool {
        match (self, value) {
            (Self::Bool, Value::Bool(_))
            | (Self::Number, Value::Number(_))
            | (Self::String, Value::String(_))
            | (Self::Array, Value::Array(_))
            | (Self::Object, Value::Object(_)) => true,
            (Self::Int, Value::Number(number)) => !number.is_f64(),
            (Self::Ints, Value::Array(items)) => items.iter().all(|item| Self::Int.accepts(item)),
            (Self::Strings, Value::Array(items)) => items.iter().all(Value::is_string),
            (Self::IntMap, Value::Object(map)) => map.values().all(|item| Self::Int.accepts(item)),
            _ => false,
        }
    }

    /// Returns the types of the inputs that can be used for the parameter.
    pub(crate) fn answers(self) -> &'static [InputType] {
        match self {
            Self::Bool => &[InputType::Bool],
            Self::Int => &[InputType::Int],
            Self::Number => &[InputType::Int, InputType::Float],
            Self::String => &[InputType::String],
            Self::Ints | Self::Strings | Self::IntMap | Self::Array | Self::Object => &[],
        }
    }

    fn describe(self) -> &'static str {
        match self {
            Self::Bool => "a bool",
            Self::Int => "an integer",
            Self::Number => "a number",
            Self::String => "a string",
            Self::Ints => "an array of integers",
            Self::Strings => "an array of strings",
            Self::IntMap => "an object with integers",
            Self::Array => "an array",
            Self::Object => "an object",
        }
    }
}
