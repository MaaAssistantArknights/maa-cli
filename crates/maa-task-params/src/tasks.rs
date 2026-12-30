//! Parameters read by MaaCore 0e0b59cab.

use std::collections::BTreeMap;

use maa_types::TaskType;
use serde::{Deserialize, Deserializer, de::Error as _};
use serde_json::{Map, Value};

use crate::{records::*, values::*};

/// A concrete task's parameters, before adding the settings of a run.
pub trait Task: Sized {
    /// The corresponding MaaCore task.
    const KIND: TaskType;

    /// Checks constraints that depend on more than one field.
    fn validate(&self) -> Result<(), &'static str> {
        Ok(())
    }

    /// Checks the completed parameters before adding them to a plan.
    fn into_task(self) -> Result<TaskParams, &'static str>;
}

/// A submitted plan must already satisfy the same constraints as a resolved task.
pub(crate) fn read_params<'de, P: Task + Deserialize<'de>, D: Deserializer<'de>>(
    de: D,
) -> Result<Box<P>, D::Error> {
    let params = Box::<P>::deserialize(de)?;
    params.validate().map_err(D::Error::custom)?;
    Ok(params)
}

define_tasks! {
    @private StartUp => start_up {
        params {
            /// Whether to launch the game before logging in.
            start_game_enabled: bool,
            /// Account to switch to. Omit to keep the current account.
            account_name: String,
        }
        injected {
            /// Client to start and log in to.
            client_type: &'a str,
        }
    }

    @private CloseDown => close_down {
        params {}
        injected {
            /// Client to stop.
            client_type: &'a str,
        }
    }

    Fight => fight {
        params {
            /// Stage name. An empty name uses the current or previous stage.
            stage: String,
            /// Maximum number of Sanity Potions to use.
            medicine: Count,
            /// Use potions expiring within this many days. Zero disables this behavior.
            medicine_expire_days: Count,
            /// Deprecated limit on expiring potions. Use `medicine_expire_days`.
            expiring_medicine: i32,
            /// Maximum amount of Originite Prime to spend.
            stone: Count,
            /// Maximum number of battles. Omit for unlimited battles.
            times: Count,
            /// Auto-deploy repetitions. Use -1 to keep the current setting or 0 for automatic selection.
            series: Series,
            /// Whether to wait for natural sanity recovery before spending Originite Prime.
            dr_grandet: bool => "DrGrandet",
        }
        no_input {
            /// Target quantities by item ID. Reaching any target ends the task.
            drops: BTreeMap<String, Count>,
        }
        injected {
            /// Client to restart if the game crashes.
            client_type: &'a str,
            /// Server used for drop recognition and reports.
            server: &'a str,
            /// Whether to report drops to Penguin Statistics.
            report_to_penguin: bool,
            /// Penguin Statistics user ID.
            penguin_id: &'a str,
            /// Whether to report drops to Yituliu.
            report_to_yituliu: bool,
            /// Yituliu user ID.
            yituliu_id: &'a str,
        }
    }

    Recruit => recruit {
        params {
            /// Whether to refresh three-star tags.
            refresh: bool,
            /// Whether to force a tag refresh.
            force_refresh: bool,
            /// Recruitment permits to keep when confirming a three-star recruitment.
            level3_recruitment_permit_reserve: Count,
            /// Strategy for choosing additional tags.
            extra_tags_mode: ExtraTagsMode,
            /// Number of recruitments to start.
            times: Count,
            /// Whether to set the timer when only calculating results.
            set_time: bool,
            /// Whether to use expedited plans.
            expedite: bool,
            /// Legacy limit on expedited plans. MaaCore ignores this limit.
            expedite_times: i32,
            /// Deprecated switch to preserve Robot tags. Use `preserve_tags`.
            skip_robot: bool,
        }
        no_input {
            /// Rarities for which to select tags.
            select: Vec<BoundedInt<1, 6>>,
            /// Rarities for which to confirm recruitment. Use `[-1]` for calculation only.
            confirm: Vec<ConfirmLevel>,
            /// Preferred three-star tags.
            first_tags: Vec<String>,
            /// Tags for which the recruitment slot is left untouched.
            preserve_tags: Vec<String>,
            /// Recruitment duration in minutes by rarity.
            recruitment_time: BTreeMap<RecruitmentLevel, RecruitmentTime>,
        }
        injected {
            /// Server used for recruitment reports.
            server: &'a str,
            /// Whether to report to Penguin Statistics.
            report_to_penguin: bool,
            /// Penguin Statistics user ID.
            penguin_id: &'a str,
            /// Whether to report to Yituliu.
            report_to_yituliu: bool,
            /// Yituliu user ID.
            yituliu_id: &'a str,
        }
    }

    Infrast => infrast {
        params {
            /// Base staffing mode.
            mode: InfrastMode,
            /// Product or order to spend drones on.
            drones: Drones,
            /// Morale threshold between 0 and 1.
            threshold: Threshold,
            /// Whether to replenish Originium Shards.
            replenish: bool,
            /// Whether to use the unassigned filter in dormitories.
            dorm_notstationed_enabled: bool,
            /// Whether to fill spare dormitory slots with operators below maximum trust.
            dorm_trust_enabled: bool,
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
            @path filename: String,
            /// Zero-based index of the plan in the file.
            plan_index: Count,
            /// Whether to continue unfinished skill mastery training.
            continue_training: bool,
        }
        no_input {
            /// Facilities to staff in order.
            facility: Vec<Facility>,
            /// Operators eligible for Fiammetta's morale recovery.
            fiammetta_targets: Vec<String>,
        }
        validate infrast
    }

    Mall => mall {
        params {
            /// Whether to visit friends' bases for credits.
            visit_friends: bool,
            /// Whether to buy items in the credit store.
            shopping: bool,
            /// Whether to ignore the blacklist when credits would overflow.
            force_shopping_if_credit_full: bool,
            /// Whether to buy only discounted items on the second pass.
            only_buy_discount: bool,
            /// Whether to stop the second pass below 300 credits.
            reserve_max_credit: bool,
            /// Whether to borrow a support unit for a battle to earn extra credits.
            credit_fight: bool,
            /// Squad slot for the credit battle.
            formation_index: FormationIndex,
            /// Deprecated fallback for `formation_index`.
            select_formation: FormationIndex,
        }
        no_input {
            /// Items to purchase first.
            buy_first: Vec<String>,
            /// Items to avoid.
            blacklist: Vec<String>,
        }
    }

    Award => award {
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

    Roguelike => roguelike {
        params {
            /// Integrated Strategies theme.
            theme: RoguelikeTheme,
            /// Exploration mode for the selected theme.
            mode: RoguelikeMode,
            /// Starting squad.
            squad: String,
            /// Starting class combination.
            roles: String,
            /// Chinese name of the first operator to recruit.
            core_char: String,
            /// Whether to borrow the first recruit as a support unit.
            use_support: bool,
            /// Whether to borrow support units from non-friends.
            use_nonfriend_support: bool,
            /// Maximum number of explorations to start.
            starts_count: Count,
            /// Difficulty level. Use -1 to keep the current setting.
            difficulty: Difficulty,
            /// Whether to stop before the final boss.
            stop_at_final_boss: bool,
            /// Whether to stop at the maximum level.
            stop_at_max_level: bool,
            /// Whether to invest Originium Ingots.
            investment_enabled: bool,
            /// Maximum number of ingots to invest.
            investments_count: Count,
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
            /// Whether to use Foldartals.
            use_foldartal: bool,
            /// Whether to detect acquired Collapsal Paradigms.
            check_collapsal_paradigms: bool,
            /// Whether to repeat checks for missed Collapsal Paradigms.
            double_check_collapsal_paradigms: bool,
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
            /// Seed to use when starting the exploration.
            start_with_seed: String,
            /// Strategy for the BlackFlow theme.
            blackflow_strategy: String,
            /// Cultivation target for the BlackFlow theme.
            blackflow_cultivation_target: BlackFlowAnimal,
            /// Bit mask of acceptable opening rewards in BlackFlow.
            blackflow_start_rewards: BoundedInt<0, 4095>,
            /// Whether to seek Utopia on the first floor of BlackFlow.
            blackflow_start_utopia: bool,
            /// Diagnostic capture mode for BlackFlow.
            blackflow_diagnostics: Diagnostics,
            /// Maximum number of diagnostic images.
            blackflow_diagnostic_image_limit: BoundedInt<0, 100>,
            /// Target node in the JieGarden theme.
            find_play_time_target: PlaytimeTarget => "find_playTime_target",
        }
        no_input {
            /// Opening recruits in order, with a name and support preference for each.
            core_char_list: Vec<StartingOperator>,
            /// Desired starting Foldartals.
            start_foldartal_list: Vec<String>,
            /// Desired opening rewards by name.
            collectible_mode_start_list: BTreeMap<String, bool>,
            /// Desired Collapsal Paradigms.
            expected_collapsal_paradigms: Vec<String>,
            /// Opening recruits for the preparatory exploration.
            collectible_mode_core_char_list: Vec<StartingOperator>,
            /// Starting animals to seek in BlackFlow.
            blackflow_start_animals: Vec<BlackFlowAnimal>,
            /// Opening rewards in order of preference.
            blackflow_start_reward_priority: Vec<BlackFlowReward>,
        }
        validate roguelike
    }

    Copilot => copilot {
        params {
            /// Path to a single battle plan. Takes precedence over `copilot_list`.
            @path filename: String,
            /// Number of repetitions for a single plan. Requires `filename`.
            loop_times: PositiveCount,
            /// Whether to use Sanity Potions.
            use_sanity_potion: bool,
            /// Whether to arrange the squad automatically.
            formation: bool,
            /// Squad slot to use.
            formation_index: FormationIndex,
            /// Whether to fill spare slots with operators to gain trust.
            add_trust: bool,
            /// Whether to ignore unmet operator requirements.
            ignore_requirements: bool,
            /// Policy for borrowing support units.
            support_unit_usage: SupportUnitUsage,
            /// Support operator to borrow.
            support_unit_name: String,
            /// Path to operator data for automatic squad formation.
            @path operbox_data_path: String,
        }
        no_input {
            /// Battle plans to run in order.
            @path copilot_list: Vec<CopilotEntry>,
            /// Additional operators to put in the squad.
            user_additional: Vec<AdditionalOperator>,
        }
        validate copilot
    }

    SSSCopilot => sss_copilot {
        params {
            /// Path to the Stationary Security Service battle plan.
            @path filename: String,
            /// Number of repetitions.
            loop_times: PositiveCount,
        }
    }

    ParadoxCopilot => paradox_copilot {
        params {
            /// Path to a single Paradox Simulation battle plan.
            @path filename: String,
        }
        no_input {
            /// Battle plan files or records.
            @path list: ParadoxList,
        }
        validate paradox_copilot
    }

    Depot => depot { params {} }

    OperBox => oper_box { params {} }

    Reclamation => reclamation {
        params {
            /// Reclamation Algorithm theme.
            theme: ReclamationTheme,
            /// Mode for the chosen theme.
            mode: ReclamationMode,
            /// Whether to buy out the store when finished.
            clear_store: bool,
            /// How to increment the item count.
            increment_mode: IncrementMode,
            /// Maximum number of crafting batches at a time.
            num_craft_batches: Count,
        }
        no_input {
            /// Items to craft.
            tools_to_craft: Vec<String>,
        }
        validate reclamation
    }

    Custom => custom {
        params {}
        no_input {
            /// Task names in matching order.
            task_names: Vec<String>,
            /// Options specific to the chosen task.
            params: Map<String, Value>,
        }
    }

    SingleStep => single_step {
        params {
            /// Operation type.
            step_type: StepType => "type",
            /// Operation subtype.
            subtype: StepSubtype,
        }
        no_input {
            /// Parameters specific to this operation.
            details: Map<String, Value>,
        }
        validate single_step
    }

    VideoRecognition => video_recognition {
        params {
            /// Video file to analyze.
            @path filename: String,
        }
    }

    SwitchTheme => switch_theme {
        params {}
        no_input {
            /// Candidate themes as named in the game.
            themes: Vec<String>,
        }
    }

    OperProgress => oper_progress {
        params {}
        no_input {
            /// Operator training plans, including target elite and skill levels.
            plans: Vec<ProgressPlan>,
        }
    }

    StrongholdProtocol => stronghold_protocol {
        params {
            /// Run mode, `score` or `badge`.
            mode: StrongholdMode,
            /// Season for badge runs.
            theme: StrongholdTheme,
            /// Target clear count per strategy.
            target: BadgeTarget,
            /// Target number of wins.
            runs: PositiveCount,
            /// Attempt limit. Zero allows unlimited attempts.
            attempts: Count,
        }
    }
}

impl fight::Params {
    /// Subtracts completed battles and supplies used. Returns whether the battle limit was reached.
    pub fn reduce_limits(&mut self, times: i64, medicine: i64, stone: i64) -> bool {
        lower(self.medicine.as_mut(), medicine);
        lower(self.stone.as_mut(), stone);
        lower(self.times.as_mut(), times)
    }

    /// Subtracts a drop and returns whether its target was reached.
    pub fn reduce_drop_target(&mut self, id: &str, count: i64) -> bool {
        lower(
            self.drops.as_mut().and_then(|drops| drops.get_mut(id)),
            count,
        )
    }
}

impl recruit::Params {
    /// Returns whether the recruitment limit was reached.
    pub fn reduce_times(&mut self, recruited: i64) -> bool {
        lower(self.times.as_mut(), recruited)
    }
}

impl mall::Params {
    /// Skips the credit fight if it was enabled.
    pub fn skip_credit_fight(&mut self) {
        if let Some(credit_fight) = &mut self.credit_fight {
            *credit_fight = false;
        }
    }
}

impl roguelike::Params {
    /// Returns whether the investment limit was reached. An ongoing exploration can still resume.
    pub fn reduce_limits(&mut self, starts: i64, investments: i64) -> bool {
        lower(self.starts_count.as_mut(), starts);
        lower(self.investments_count.as_mut(), investments)
    }
}

/// Lowers a limit by what is done, and returns whether it has been reached. Does nothing if there
/// is no such limit.
fn lower(limit: Option<&mut Count>, done: i64) -> bool {
    if done > 0
        && let Some(limit) = limit
    {
        *limit = limit.remaining(done);
        return *limit == Count::MIN;
    }
    false
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_types::TaskType;
    use serde_json::json;

    use super::*;

    #[test]
    fn core_parameters_use_wire_names_and_reject_unknown_fields() {
        let raw = json!({"times": 4, "DrGrandet": true});
        let mut task =
            TaskParams::from_params(TaskType::Fight, raw.as_object().unwrap().clone()).unwrap();
        assert_eq!(task.kind(), TaskType::Fight);

        let wire = json!({"type": "Fight", "params": raw});
        assert_eq!(json!(task), wire);
        assert_eq!(serde_json::from_value::<TaskParams>(wire).unwrap(), task);
        let TaskParams::Fight(params) = &mut task else {
            panic!("expected Fight")
        };
        assert_eq!(params.dr_grandet, Some(true));
        params.times = None;
        assert_eq!(json!(params), json!({"DrGrandet": true}));
        let fight = serde_json::from_value::<fight::Params>(json!({
            "times": null
        }))
        .unwrap();
        assert_eq!(json!(fight), json!({}));
        for key in [
            "time",
            "enable",
            "client_type",
            "server",
            "report_to_penguin",
        ] {
            assert!(serde_json::from_value::<fight::Params>(json!({key: null})).is_err());
        }
    }

    #[cfg(feature = "template")]
    #[test]
    fn questions_use_the_parameter_type() {
        let questions = json!({
            "enable": {"default": true},
            "times": {},
            "medicine": {"options": [0, 1]},
            "DrGrandet": {"default": false},
            "stage": {"options": ["CE-5", {"value": "CE-6", "description": "LMD"}], "default_index": 2},
        });
        let inputs: fight::Inputs = serde_json::from_value(questions.clone()).unwrap();
        assert_eq!(json!(inputs), questions);
        let _: Option<maa_question::Confirm> = inputs.enable;
        for invalid in [
            json!({"enable": {"options": [true, false]}}),
            json!({"enable": {"type": "bool", "default": true}}),
            json!({"time": {"default": 1}}),
            json!({"times": {"type": "int"}}),
            json!({"times": {"options": []}}),
            json!({"times": {"default_index": 0}}),
            json!({"drops": {}}),
            json!({"client_type": {}}),
        ] {
            assert!(serde_json::from_value::<fight::Inputs>(invalid).is_err());
        }
    }
}
