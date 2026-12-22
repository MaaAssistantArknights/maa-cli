use maa_types::TaskType;
use serde_json::{Map, Value};

/// A parameter whose type MaaCore does not accept. It would silently use its default instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WrongType {
    pub name: String,
    pub expected: &'static str,
}

/// The type of a parameter.
#[derive(Clone, Copy)]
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

/// The parameters that MaaCore v6.23.5 reads, except `enable` and those set by the profile.
pub(crate) fn known(task_type: TaskType) -> &'static [(&'static str, Kind)] {
    use Kind::*;

    match task_type {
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
    }
}

/// Checks the types of known parameters and returns the names of unknown ones.
pub(crate) fn check(
    task_type: TaskType,
    params: &Map<String, Value>,
) -> Result<Vec<&str>, WrongType> {
    let known = known(task_type);
    let mut unknown = Vec::new();
    for (name, value) in params {
        if name == "enable" {
            Kind::Bool.check(name, value)?;
        } else if let Some((_, kind)) = known.iter().find(|(known, _)| known == name) {
            kind.check(name, value)?;
        } else {
            unknown.push(name.as_str());
        }
    }
    Ok(unknown)
}

impl Kind {
    fn check(self, name: &str, value: &Value) -> Result<(), WrongType> {
        let (valid, expected) = match self {
            Self::Bool => (value.is_boolean(), "a bool"),
            Self::Int => (is_int(value), "a 32-bit integer"),
            Self::Number => (value.is_number(), "a number"),
            Self::String => (value.is_string(), "a string"),
            Self::Ints => (is_array_of(value, is_int), "an array of 32-bit integers"),
            Self::Strings => (is_array_of(value, Value::is_string), "an array of strings"),
            Self::IntMap => match value {
                Value::Object(fields) => {
                    for (field, value) in fields {
                        Self::Int.check(&format!("{name}.{field}"), value)?;
                    }
                    (true, "")
                }
                _ => (false, "an object of integers"),
            },
            Self::Array => (value.is_array(), "an array"),
            Self::Object => (value.is_object(), "an object"),
        };
        if valid {
            Ok(())
        } else {
            Err(WrongType {
                name: name.to_owned(),
                expected,
            })
        }
    }
}

fn is_array_of(value: &Value, is_item: impl Fn(&Value) -> bool) -> bool {
    value
        .as_array()
        .is_some_and(|items| items.iter().all(is_item))
}

fn is_int(value: &Value) -> bool {
    value.as_i64().is_some_and(|n| i32::try_from(n).is_ok())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::context::PROFILE_PARAMS;

    fn check(task_type: TaskType, params: Value) -> Result<Vec<String>, WrongType> {
        let Value::Object(params) = params else {
            panic!("{params} is not an object");
        };
        super::check(task_type, &params)
            .map(|unknown| unknown.into_iter().map(str::to_owned).collect())
    }

    #[test]
    fn valid_fight_parameters() {
        let params = json!({
            "enable": true,
            "stage": "",
            "medicine": 1,
            "medicine_expire_days": 2,
            "expiring_medicine": 0,
            "stone": 0,
            "times": i32::MAX,
            "series": -1,
            "drops": { "30011": 10 },
            "DrGrandet": false,
        });
        assert_eq!(check(TaskType::Fight, params), Ok(Vec::new()));
    }

    #[test]
    fn wrong_types_of_fight_parameters() {
        for (params, name, expected) in [
            (json!({ "enable": 1 }), "enable", "a bool"),
            (json!({ "stage": 1 }), "stage", "a string"),
            (json!({ "medicine": "1" }), "medicine", "a 32-bit integer"),
            (json!({ "stone": 1.0 }), "stone", "a 32-bit integer"),
            (json!({ "times": 1_u64 << 31 }), "times", "a 32-bit integer"),
            (
                json!({ "drops": ["30011"] }),
                "drops",
                "an object of integers",
            ),
            (
                json!({ "drops": { "30011": "1" } }),
                "drops.30011",
                "a 32-bit integer",
            ),
        ] {
            assert_eq!(
                check(TaskType::Fight, params),
                Err(WrongType {
                    name: name.to_owned(),
                    expected
                })
            );
        }
    }

    #[test]
    fn wrong_types_of_other_tasks() {
        for (task_type, params, name, expected) in [
            (TaskType::Depot, json!({ "enable": 0 }), "enable", "a bool"),
            (
                TaskType::Recruit,
                json!({ "select": [4, "5"] }),
                "select",
                "an array of 32-bit integers",
            ),
            (
                TaskType::Mall,
                json!({ "blacklist": "furniture" }),
                "blacklist",
                "an array of strings",
            ),
            (
                TaskType::Infrast,
                json!({ "threshold": "0.3" }),
                "threshold",
                "a number",
            ),
            (
                TaskType::Copilot,
                json!({ "copilot_list": {} }),
                "copilot_list",
                "an array",
            ),
            (
                TaskType::Custom,
                json!({ "params": [] }),
                "params",
                "an object",
            ),
        ] {
            assert_eq!(
                check(task_type, params),
                Err(WrongType {
                    name: name.to_owned(),
                    expected
                })
            );
        }
        let params = json!({ "facility": ["Mfg"], "threshold": 1, "mode": 0 });
        assert_eq!(check(TaskType::Infrast, params), Ok(Vec::new()));
    }

    #[test]
    fn unknown_parameters_are_listed() {
        let params = json!({ "stage": "1-7", "medicines": "x" });
        assert_eq!(
            check(TaskType::Fight, params.clone()),
            Ok(vec!["medicines".to_owned()])
        );
        assert_eq!(
            check(TaskType::Mall, params),
            Ok(vec!["stage".to_owned(), "medicines".to_owned()])
        );
    }

    #[test]
    fn parameters_of_the_profile_are_not_known() {
        for task_type in TaskType::VARIANTS {
            for (name, _) in known(task_type) {
                assert!(!PROFILE_PARAMS.contains(name), "{task_type}: {name}");
            }
        }
    }
}
