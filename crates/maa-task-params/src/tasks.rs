//! Parameters read by MaaCore v6.23.5.

use std::collections::BTreeMap;

use serde_json::{Map, Number, Value};

#[cfg(feature = "template")]
use crate::field::Field;

injected_fields! {
    client_type: String,
    server: String,
    report_to_penguin: bool,
    penguin_id: String,
    report_to_yituliu: bool,
    yituliu_id: String,
}

task_params! {
    StartUp => start_up ["startup", "STARTUP"] {
        params {
            /// Whether to launch the game before logging in.
            start_game_enabled: bool,
            /// Account to switch to. Omit to keep the current account.
            account_name: String,
        }
        injected {
            /// Client to start and log in to.
            client_type,
        }
    }

    CloseDown => close_down ["closedown", "CLOSEDOWN"] {
        params {}
        injected {
            /// Client to stop.
            client_type,
        }
    }

    Fight => fight ["fight", "FIGHT"] {
        params {
            /// Stage name. An empty name uses the current or previous stage.
            stage: String,
            /// Maximum number of Sanity Potions to use.
            medicine: i64,
            /// Use potions expiring within this many days. Zero disables this behavior.
            medicine_expire_days: i64,
            /// Deprecated limit on expiring potions. Use `medicine_expire_days`.
            expiring_medicine: i64,
            /// Maximum amount of Originite Prime to spend.
            stone: i64,
            /// Maximum number of battles. Omit for unlimited battles.
            times: i64,
            /// Auto-deploy repetitions. Use -1 to keep the current setting or 0 for automatic selection.
            series: i64,
            /// Target quantities by item ID. Reaching any target ends the task.
            @no_input drops: BTreeMap<String, i64>,
            /// Whether to wait for natural sanity recovery before spending Originite Prime.
            dr_grandet: bool => "DrGrandet",
        }
        injected {
            /// Client to restart if the game crashes.
            client_type,
            /// Server used for drop recognition and reports.
            server,
            /// Whether to report drops to Penguin Statistics.
            report_to_penguin,
            /// Penguin Statistics user ID.
            penguin_id,
            /// Whether to report drops to Yituliu.
            report_to_yituliu,
            /// Yituliu user ID.
            yituliu_id,
        }
    }

    Recruit => recruit ["recruit", "RECRUIT"] {
        params {
            /// Whether to refresh three-star tags.
            refresh: bool,
            /// Whether to force a tag refresh.
            force_refresh: bool,
            /// Rarities for which to select tags.
            @no_input select: Vec<i64>,
            /// Rarities for which to confirm recruitment. An empty list only calculates results.
            @no_input confirm: Vec<i64>,
            /// Recruitment permits to keep when confirming a three-star recruitment.
            level3_recruitment_permit_reserve: i64,
            /// Preferred three-star tags.
            @no_input first_tags: Vec<String>,
            /// Strategy for choosing additional tags.
            extra_tags_mode: i64,
            /// Number of recruitments to start.
            times: i64,
            /// Whether to set the timer when only calculating results.
            set_time: bool,
            /// Whether to use expedited plans.
            expedite: bool,
            /// Legacy limit on expedited plans. MaaCore ignores this limit.
            expedite_times: i64,
            /// Deprecated switch to preserve Robot tags. Use `preserve_tags`.
            skip_robot: bool,
            /// Tags for which the recruitment slot is left untouched.
            @no_input preserve_tags: Vec<String>,
            /// Recruitment duration in minutes by rarity.
            @no_input recruitment_time: BTreeMap<String, i64>,
        }
        injected {
            /// Server used for recruitment reports.
            server,
            /// Whether to report to Penguin Statistics.
            report_to_penguin,
            /// Penguin Statistics user ID.
            penguin_id,
            /// Whether to report to Yituliu.
            report_to_yituliu,
            /// Yituliu user ID.
            yituliu_id,
        }
    }

    Infrast => infrast ["infrast", "INFRAST"] {
        params {
            /// Base staffing mode.
            mode: i64,
            /// Facilities to staff in order.
            @no_input facility: Vec<String>,
            /// Product or order to spend drones on.
            drones: String,
            /// Morale threshold between 0 and 1.
            threshold: Number,
            /// Whether to replenish Originium Shards.
            replenish: bool,
            /// Whether to use the unassigned filter in dormitories.
            dorm_notstationed_enabled: bool,
            /// Whether to fill spare dormitory slots with operators below maximum trust.
            dorm_trust_enabled: bool,
            /// Operators eligible for Fiammetta's morale recovery.
            @no_input fiammetta_targets: Vec<String>,
            /// Whether to use Fiammetta's morale recovery when changing shifts.
            fiammetta_recovery_enabled: bool,
            /// Whether to use the Pinus Sylvestris combination.
            use_pinus_sylvestris: bool,
            /// Whether to use the Perception Information combination.
            use_perception_information: bool,
            /// Whether to use the Worldly Plight combination.
            use_worldly_plight: bool,
            /// Whether to use the Abyssal Hunter combination.
            use_abyssal_hunter: bool,
            /// Whether to collect reception room message board credits.
            reception_message_board: bool,
            /// Whether to exchange clues in the reception room.
            reception_clue_exchange: bool,
            /// Whether to send clues to friends.
            reception_send_clue: bool,
            /// Path to the custom staffing plan file.
            filename: String,
            /// Zero-based index of the plan in the file.
            plan_index: i64,
            /// Whether to continue unfinished skill mastery training.
            continue_training: bool,
        }
    }

    Mall => mall ["mall", "MALL"] {
        params {
            /// Whether to visit friends' bases for credits.
            visit_friends: bool,
            /// Whether to buy items in the credit store.
            shopping: bool,
            /// Items to purchase first.
            @no_input buy_first: Vec<String>,
            /// Items to avoid.
            @no_input blacklist: Vec<String>,
            /// Whether to ignore the blacklist when credits would overflow.
            force_shopping_if_credit_full: bool,
            /// Whether to buy only discounted items on the second pass.
            only_buy_discount: bool,
            /// Whether to stop the second pass below 300 credits.
            reserve_max_credit: bool,
            /// Whether to borrow a support unit for a battle to earn extra credits.
            credit_fight: bool,
            /// Squad slot for the credit battle.
            formation_index: i64,
            /// Deprecated fallback for `formation_index`.
            select_formation: i64,
        }
    }

    Award => award ["award", "AWARD"] {
        params {
            /// Whether to claim daily and weekly mission rewards.
            award: bool,
            /// Whether to claim mail rewards.
            mail: bool,
            /// Whether to use the free daily limited headhunting attempt.
            recruit: bool,
            /// Whether to collect Orundum from the lucky wall.
            orundum: bool,
            /// Whether to collect Orundum from mining permits.
            mining: bool,
            /// Whether to collect special access rewards.
            specialaccess: bool,
            /// Whether to collect event sign-in rewards.
            signinevent: bool,
        }
    }

    Roguelike => roguelike ["roguelike", "ROGUELIKE"] {
        params {
            /// Integrated Strategies theme.
            theme: String,
            /// Exploration mode for the selected theme.
            mode: i64,
            /// Starting squad.
            squad: String,
            /// Starting class combination.
            roles: String,
            /// Chinese name of the first operator to recruit.
            core_char: String,
            /// Opening recruits in order, with a name and support preference for each.
            @no_input core_char_list: Vec<Value>,
            /// Whether to borrow the first recruit as a support unit.
            use_support: bool,
            /// Whether to borrow support units from non-friends.
            use_nonfriend_support: bool,
            /// Maximum number of explorations to start.
            starts_count: i64,
            /// Difficulty level. Use -1 to keep the current setting.
            difficulty: i64,
            /// Whether to stop before the final boss.
            stop_at_final_boss: bool,
            /// Whether to stop at the maximum level.
            stop_at_max_level: bool,
            /// Whether to invest Originium Ingots.
            investment_enabled: bool,
            /// Maximum number of ingots to invest.
            investments_count: i64,
            /// Whether to stop when the investment system is full.
            stop_when_investment_full: bool,
            /// Whether to shop after investing.
            investment_with_more_score: bool,
            /// Whether to seek a starting promotion to Elite 2.
            start_with_elite_two: bool,
            /// Whether to ignore other opening conditions when seeking Elite 2.
            only_start_with_elite_two: bool,
            /// Whether to use dice to refresh the trader's inventory.
            refresh_trader_with_dice: bool,
            /// Desired first-floor Foldartal.
            first_floor_foldartal: String,
            /// Desired starting Foldartals.
            @no_input start_foldartal_list: Vec<String>,
            /// Desired opening rewards by name.
            @no_input collectible_mode_start_list: Map<String, Value>,
            /// Whether to use Foldartals.
            use_foldartal: bool,
            /// Whether to detect acquired Collapsal Paradigms.
            check_collapsal_paradigms: bool,
            /// Whether to repeat checks for missed Collapsal Paradigms.
            double_check_collapsal_paradigms: bool,
            /// Desired Collapsal Paradigms.
            @no_input expected_collapsal_paradigms: Vec<String>,
            /// Whether to automatically switch monthly squads.
            monthly_squad_auto_iterate: bool,
            /// Whether to account for communications when switching monthly squads.
            monthly_squad_check_comms: bool,
            /// Whether to automatically switch Deep Investigations.
            deep_exploration_auto_iterate: bool,
            /// Whether to shop in collectible mode.
            collectible_mode_shopping: bool,
            /// Squad to use in collectible mode.
            collectible_mode_squad: String,
            /// Classes to use for the preparatory exploration.
            collectible_mode_roles: String,
            /// Opening recruits for the preparatory exploration.
            @no_input collectible_mode_core_char_list: Vec<Value>,
            /// Seed to use when starting the exploration.
            start_with_seed: String,
            /// Strategy for the BlackFlow theme.
            blackflow_strategy: String,
            /// Cultivation target for the BlackFlow theme.
            blackflow_cultivation_target: String,
            /// Starting animals to seek in BlackFlow.
            @no_input blackflow_start_animals: Vec<String>,
            /// Bit mask of acceptable opening rewards in BlackFlow.
            blackflow_start_rewards: i64,
            /// Whether to seek Utopia on the first floor of BlackFlow.
            blackflow_start_utopia: bool,
            /// Opening rewards in order of preference.
            @no_input blackflow_start_reward_priority: Vec<String>,
            /// Diagnostic capture mode for BlackFlow.
            blackflow_diagnostics: String,
            /// Maximum number of diagnostic images.
            blackflow_diagnostic_image_limit: i64,
            /// Target node in the JieGarden theme.
            find_play_time_target: i64 => "find_playTime_target",
        }
    }

    Copilot => copilot ["copilot", "COPILOT"] {
        params {
            /// Path to a single battle plan. Takes precedence over `copilot_list`.
            filename: String,
            /// Battle plans to run in order.
            @no_input copilot_list: Vec<Value>,
            /// Number of repetitions.
            loop_times: i64,
            /// Whether to use Sanity Potions.
            use_sanity_potion: bool,
            /// Whether to arrange the squad automatically.
            formation: bool,
            /// Squad slot to use.
            formation_index: i64,
            /// Additional operators to put in the squad.
            @no_input user_additional: Vec<Value>,
            /// Whether to fill spare slots with operators to gain trust.
            add_trust: bool,
            /// Whether to ignore unmet operator requirements.
            ignore_requirements: bool,
            /// Policy for borrowing support units.
            support_unit_usage: i64,
            /// Support operator to borrow.
            support_unit_name: String,
            /// Path to operator data for automatic squad formation.
            operbox_data_path: String,
        }
    }

    SSSCopilot => sss_copilot ["ssscopilot", "SSSCOPILOT"] {
        params {
            /// Path to the Stationary Security Service battle plan.
            filename: String,
            /// Number of repetitions.
            loop_times: i64,
        }
    }

    ParadoxCopilot => paradox_copilot ["paradoxcopilot", "PARADOXCOPILOT"] {
        params {
            /// Path to a single Paradox Simulation battle plan.
            filename: String,
            /// Battle plan files or records.
            @no_input list: Vec<Value>,
        }
    }

    Depot => depot ["depot", "DEPOT"] { params {} }

    OperBox => oper_box ["operbox", "OPERBOX"] { params {} }

    Reclamation => reclamation ["reclamation", "RECLAMATION"] {
        params {
            /// Reclamation Algorithm theme.
            theme: String,
            /// Mode for the chosen theme.
            mode: i64,
            /// Items to craft.
            @no_input tools_to_craft: Vec<String>,
            /// Whether to buy out the store when finished.
            clear_store: bool,
            /// How to increment the item count.
            increment_mode: i64,
            /// Maximum number of crafting batches at a time.
            num_craft_batches: i64,
        }
    }

    Custom => custom ["custom", "CUSTOM"] {
        params {
            /// Task names in matching order.
            @no_input task_names: Vec<String>,
            /// Options specific to the chosen task.
            @no_input params: Map<String, Value>,
        }
    }

    SingleStep => single_step ["singlestep", "SINGLESTEP"] {
        params {
            /// Operation type.
            step_type: String => "type",
            /// Operation subtype.
            subtype: String,
            /// Parameters specific to this operation.
            @no_input details: Map<String, Value>,
        }
    }

    VideoRecognition => video_recognition ["videorecognition", "VIDEORECOGNITION"] {
        params {
            /// Video file to analyze.
            filename: String,
        }
    }

    SwitchTheme => switch_theme ["switchtheme", "SWITCHTHEME"] {
        params {
            /// Candidate themes as named in the game.
            @no_input themes: Vec<String>,
        }
    }

    OperProgress => oper_progress ["operprogress", "OPERPROGRESS"] {
        params {
            /// Operator training plans, including target elite and skill levels.
            @no_input plans: Vec<Value>,
        }
    }

    StrongholdProtocol => stronghold_protocol ["strongholdprotocol", "STRONGHOLDPROTOCOL"] {
        params {
            /// Run mode, `score` or `badge`.
            mode: String,
            /// Season for badge runs.
            theme: String,
            /// Target clear count per strategy.
            target: i64,
            /// Target number of wins.
            runs: i64,
            /// Attempt limit. Zero allows unlimited attempts.
            attempts: i64,
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_types::TaskType;
    use serde_json::json;

    use super::*;

    #[test]
    fn core_parameters_keep_wire_names_and_extensions() {
        let raw = json!({"times": 4, "DrGrandet": true, "future": {"key": [1, 2]}});
        let mut task =
            TaskParams::from_params(TaskType::Fight, raw.as_object().unwrap().clone()).unwrap();
        assert_eq!(task.kind(), TaskType::Fight);
        assert_eq!(json!(task.as_params()), raw);
        let wire = json!({"type": "Fight", "params": raw});
        assert_eq!(json!(task), wire);
        assert_eq!(serde_json::from_value::<TaskParams>(wire).unwrap(), task);
        let TaskParams::Fight(params) = &mut task else {
            panic!("expected Fight")
        };
        assert_eq!(params.dr_grandet, Some(true));
        params.times = None;
        assert_eq!(
            json!(task.as_params()),
            json!({"DrGrandet": true, "future": {"key": [1, 2]}})
        );
        assert!(serde_json::from_value::<Fight>(json!({"times": null})).is_err());
    }

    #[cfg(feature = "template")]
    #[test]
    fn questions_and_partial_changes_use_the_parameter_type() {
        let questions = json!({
            "times": {"type": "int"},
            "DrGrandet": {"default": false},
            "stage": {"options": ["CE-5", {"value": "CE-6", "description": "LMD"}], "default_index": 2},
            "future": {"default": 1.5},
        });
        let inputs: fight::Inputs = serde_json::from_value(questions.clone()).unwrap();
        assert_eq!(json!(inputs), questions);
        let patch = json!({"times": {"default_index": 1}, "future": {"allow_custom": false}});
        let changes: fight::InputChanges = serde_json::from_value(patch.clone()).unwrap();
        assert_eq!(json!(changes), patch);
        for invalid in [
            json!({"times": {"type": "string"}}),
            json!({"times": {"options": []}}),
            json!({"times": {"default_index": 0}}),
            json!({"drops": {"type": "int"}}),
            json!({"client_type": {"type": "string"}}),
        ] {
            assert!(serde_json::from_value::<fight::Inputs>(invalid.clone()).is_err());
            assert!(serde_json::from_value::<fight::InputChanges>(invalid).is_err());
        }
        assert!(serde_json::from_value::<fight::Params>(json!({"server": "CN"})).is_err());
    }
}
