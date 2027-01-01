use anyhow::bail;
use clap::builder::{PossibleValuesParser, TypedValueParser};
use maa_task_params::{Count, Difficulty, RoguelikeMode, RoguelikeTheme, roguelike};

#[derive(clap::Args)]
pub struct RoguelikeParams {
    /// Theme of the roguelike
    #[arg(value_parser = PossibleValuesParser::new([
        "Phantom", "Mizuki", "Sami", "Sarkaz", "JieGarden", "BlackFlow",
    ]).try_map(|s| s.parse::<RoguelikeTheme>()))]
    theme: RoguelikeTheme,
    /// Mode of the roguelike (BlackFlow supports only 0 and 1 in this command)
    ///
    /// 0: mode for score;
    /// 1: mode for ingots;
    /// 4: mode for starting with specified rewards;
    /// 5: mode for collapsal paradigms, only for Sami, use with `expected_collapsal_paradigms`;
    /// 6: mode for monthly squad rewards;
    /// 7: mode for deep exploration rewards
    #[arg(long, default_value = "0",
        value_parser = PossibleValuesParser::new(["0", "1", "4", "5", "6", "7"])
            .try_map(|s| s.parse::<RoguelikeMode>()))]
    mode: RoguelikeMode,

    // TODO: input localized names, maybe during initialization of tasks

    // Start related parameters
    /// Squad to start with in Chinese, e.g. "指挥分队" (default), "后勤分队"
    #[arg(long)]
    squad: Option<String>,
    /// Starting core operator in Chinese, e.g. "维什戴尔"
    #[arg(long)]
    core_char: Option<String>,
    /// Starting operators recruitment combination in Chinese, e.g. "取长补短", "先手必胜"
    /// (default)
    #[arg(long)]
    roles: Option<String>,

    /// Stop after given count, if not given, never stop
    #[arg(long, alias = "start-count")]
    starts_count: Option<Count>,

    /// Difficulty, not valid for Phantom theme (no numerical difficulty)
    ///
    /// If the given difficulty is larger than the maximum difficulty of the theme, it will be
    /// capped to the maximum difficulty. Omit or use -1 to keep the current difficulty.
    #[arg(long, allow_negative_numbers = true)]
    difficulty: Option<Difficulty>,

    // Investment related parameters
    /// Disable investment
    #[arg(long)]
    disable_investment: bool,
    /// Try to gain more score in investment mode
    ///
    /// By default, some actions will be skipped in investment mode to save time.
    /// If this option is enabled, try to gain exp score in investment mode.
    #[arg(long)]
    investment_with_more_score: bool,
    /// Stop exploration investment reaches given count
    #[arg(long)]
    investments_count: Option<Count>,
    /// Do not stop exploration when investment is full
    #[arg(long)]
    no_stop_when_investment_full: bool,

    // Support related parameters
    /// Use support operator
    #[arg(long)]
    use_support: bool,
    /// Use non-friend support operator
    #[arg(long)]
    use_nonfriend_support: bool,

    // Elite related parameters
    /// Start with elite two (mode 4 only)
    #[arg(long)]
    start_with_elite_two: bool,
    /// Only start with elite two
    #[arg(long, requires = "start_with_elite_two")]
    only_start_with_elite_two: bool,

    /// Stop exploration before final boss
    #[arg(long)]
    stop_at_final_boss: bool,

    // Mizuki specific parameters
    /// Whether to refresh trader with dice (only available in Mizuki theme)
    #[arg(long)]
    refresh_trader_with_dice: bool,

    // Sami specific parameters
    // Foldartal related parameters
    /// Whether to use Foldartal in Sami theme
    #[arg(long)]
    use_foldartal: bool,
    /// A list of expected Foldartal to be started with
    #[arg(short = 'F', long)]
    start_foldartals: Vec<String>,
    /// A list of expected collapsal paradigms
    #[arg(short = 'P', long)]
    expected_collapsal_paradigms: Vec<String>,

    // Sarkaz specific parameters
    /// Fixed seed for investment mode, only available in Sarkaz theme and mode 1
    #[arg(long)]
    start_with_seed: Option<String>,
}

impl super::Preset for RoguelikeParams {
    type Params = roguelike::Params;

    async fn into_params(self, _: &super::PresetContext<'_>) -> anyhow::Result<Self::Params> {
        let theme = self.theme;
        let mode = self.mode;

        let sami = theme == RoguelikeTheme::Sami;
        let paradigms = sami && mode == RoguelikeMode::CollapsalParadigms;
        if paradigms && self.expected_collapsal_paradigms.is_empty() {
            bail!("At least one expected collapsal paradigm is required when mode 5 is enabled");
        }
        let difficulty = if theme == RoguelikeTheme::Phantom && self.difficulty.is_some() {
            log::warn!("Difficulty is not valid for Phantom theme, ignored");
            None
        } else {
            self.difficulty
        };
        let investment = !self.disable_investment;
        let seeded = theme == RoguelikeTheme::Sarkaz && mode == RoguelikeMode::Investment;

        Ok(roguelike::Params {
            theme: Some(theme),
            mode: Some(mode),
            start_with_elite_two: self.start_with_elite_two.then_some(true),
            only_start_with_elite_two: self
                .start_with_elite_two
                .then_some(self.only_start_with_elite_two),
            start_foldartal_list: (sami && !self.start_foldartals.is_empty())
                .then_some(self.start_foldartals),
            squad: self.squad,
            roles: self.roles,
            core_char: self.core_char,
            core_char_list: None,
            use_support: self.use_support.then_some(true),
            use_nonfriend_support: self.use_support.then_some(self.use_nonfriend_support),
            starts_count: self.starts_count,
            difficulty,
            stop_at_final_boss: Some(self.stop_at_final_boss),
            stop_at_max_level: None,
            investment_enabled: Some(investment),
            investments_count: self.investments_count.filter(|_| investment),
            investment_with_more_score: investment.then_some(self.investment_with_more_score),
            stop_when_investment_full: investment.then_some(!self.no_stop_when_investment_full),
            refresh_trader_with_dice: (theme == RoguelikeTheme::Mizuki)
                .then_some(self.refresh_trader_with_dice),
            first_floor_foldartal: None,
            collectible_mode_start_list: None,
            use_foldartal: sami.then_some(self.use_foldartal),
            check_collapsal_paradigms: paradigms.then_some(true),
            double_check_collapsal_paradigms: paradigms.then_some(true),
            expected_collapsal_paradigms: paradigms.then_some(self.expected_collapsal_paradigms),
            monthly_squad_auto_iterate: None,
            monthly_squad_check_comms: None,
            deep_exploration_auto_iterate: None,
            collectible_mode_shopping: None,
            collectible_mode_squad: None,
            collectible_mode_roles: None,
            collectible_mode_core_char_list: None,
            start_with_seed: self.start_with_seed.filter(|_| seeded),
            blackflow_strategy: None,
            blackflow_cultivation_target: None,
            blackflow_start_animals: None,
            blackflow_start_rewards: None,
            blackflow_start_utopia: None,
            blackflow_start_reward_priority: None,
            find_play_time_target: None,
            blackflow_diagnostics: None,
            blackflow_diagnostic_image_limit: None,
        })
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use clap::Parser;
    use maa_json_ext::{MapOps, object};
    use serde_json::Value;

    use crate::command::{Cli, Command};

    #[test]
    fn parse_roguelike_params() {
        fn parse<I, T>(args: I) -> Result<Value, anyhow::Error>
        where
            I: IntoIterator<Item = T>,
            T: Into<std::ffi::OsString> + Clone,
        {
            let command = Cli::try_parse_from(args)?.command;
            match command {
                Command::Roguelike { params, .. } => super::super::params(params),
                _ => panic!("Not a Roguelike command"),
            }
        }

        let default_params = object!(
            "mode" => 0,
            "investment_enabled" => true,
            "investment_with_more_score" => false,
            "stop_when_investment_full" => true,
            "stop_at_final_boss" => false,
        );

        assert_eq!(
            parse(["maa", "roguelike", "Phantom"]).unwrap(),
            default_params.join(object!("theme" => "Phantom")),
        );
        assert!(parse(["maa", "roguelike", "Phantom", "--mode", "5"]).is_err());
        for mode in ["2", "3", "8"] {
            assert!(parse(["maa", "roguelike", "Phantom", "--mode", mode]).is_err());
        }
        assert!(parse(["maa", "roguelike", "Sarkaz", "--mode=10001"]).is_err());
        assert!(parse(["maa", "roguelike", "Sarkaz", "--start-with-elite-two"]).is_err());
        assert!(
            parse([
                "maa",
                "roguelike",
                "Sarkaz",
                "--mode=4",
                "--only-start-with-elite-two"
            ])
            .is_err()
        );
        assert_eq!(
            parse(["maa", "roguelike", "JieGarden"]).unwrap()["theme"],
            "JieGarden"
        );
        for mode in ["6", "7"] {
            assert_eq!(
                parse(["maa", "roguelike", "Phantom", "--mode", mode]).unwrap(),
                default_params.join(object!(
                    "theme" => "Phantom",
                    "mode" => mode.parse::<i32>().unwrap(),
                )),
            );
        }

        assert_eq!(
            parse(["maa", "roguelike", "BlackFlow"]).unwrap(),
            default_params.join(object!("theme" => "BlackFlow")),
        );
        assert_eq!(
            parse(["maa", "roguelike", "BlackFlow", "--mode=1"]).unwrap(),
            default_params.join(object!("theme" => "BlackFlow", "mode" => 1)),
        );
        assert!(parse(["maa", "roguelike", "BlackFlow", "--mode=4"]).is_err());
        assert_eq!(
            parse(["maa", "roguelike", "Sami", "--difficulty", "-1"]).unwrap()["difficulty"],
            -1
        );
        assert!(parse(["maa", "roguelike", "Sami", "--difficulty=-2"]).is_err());

        // Difficulty is ignored for Phantom theme
        assert_eq!(
            parse(["maa", "roguelike", "Phantom", "--difficulty", "15"]).unwrap(),
            default_params.join(object!("theme" => "Phantom")),
        );

        assert_eq!(
            parse([
                "maa",
                "roguelike",
                "Sarkaz",
                "--squad",
                "蓝图测绘分队",
                "--roles",
                "取长补短",
                "--core-char",
                "维什戴尔",
                "--start-count=100",
                "--difficulty=15",
            ])
            .unwrap(),
            default_params.join(object!(
                "theme" => "Sarkaz",
                "squad" => "蓝图测绘分队",
                "roles" => "取长补短",
                "core_char" => "维什戴尔",
                "starts_count" => 100,
                "difficulty" => 15,
            )),
        );

        assert_eq!(
            parse(["maa", "roguelike", "Sarkaz", "--disable-investment"]).unwrap(),
            // Can't use default_params here because some fields are removed in this case
            object!(
                "theme" => "Sarkaz",
                "mode" => 0,
                "investment_enabled" => false,
                "stop_at_final_boss" => false,
            ),
        );
        assert_eq!(
            parse([
                "maa",
                "roguelike",
                "Sarkaz",
                "--investment-with-more-score",
                "--investments-count=100",
                "--no-stop-when-investment-full"
            ])
            .unwrap(),
            default_params.join(object!(
                "theme" => "Sarkaz",
                "investment_with_more_score" => true,
                "investments_count" => 100,
                "stop_when_investment_full" => false,
            )),
        );

        assert_eq!(
            parse([
                "maa",
                "roguelike",
                "Sarkaz",
                "--mode=4",
                "--use-support",
                "--use-nonfriend-support",
                "--start-with-elite-two",
                "--only-start-with-elite-two",
                "--stop-at-final-boss",
            ])
            .unwrap(),
            default_params.join(object!(
                "theme" => "Sarkaz",
                "mode" => 4,
                "use_support" => true,
                "use_nonfriend_support" => true,
                "start_with_elite_two" => true,
                "only_start_with_elite_two" => true,
                "stop_at_final_boss" => true,
            )),
        );

        assert_eq!(
            parse(["maa", "roguelike", "Mizuki"]).unwrap(),
            default_params.join(object!(
                "theme" => "Mizuki",
                "refresh_trader_with_dice" => false,
            )),
        );

        assert_eq!(
            parse(["maa", "roguelike", "Mizuki", "--refresh-trader-with-dice"]).unwrap(),
            default_params.join(object!(
                "theme" => "Mizuki",
                "refresh_trader_with_dice" => true,
            )),
        );

        assert_eq!(
            parse([
                "maa",
                "roguelike",
                "Sami",
                "--use-foldartal",
                "-F英雄",
                "-F大地"
            ])
            .unwrap(),
            default_params.join(object!(
                "theme" => "Sami",
                "use_foldartal" => true,
                "start_foldartal_list" => Value::Array(vec![
                    Value::from("英雄"),
                    Value::from("大地"),
                ]),
            )),
        );
        assert!(parse(["maa", "roguelike", "Sami", "--mode", "5"]).is_err());
        assert_eq!(
            parse([
                "maa",
                "roguelike",
                "Sami",
                "--mode=5",
                "-P目空一些",
                "-P图像损坏",
            ])
            .unwrap(),
            default_params.join(object!(
                "theme" => "Sami",
                "mode" => 5,
                "use_foldartal" => false,
                "check_collapsal_paradigms" => true,
                "double_check_collapsal_paradigms" => true,
                "expected_collapsal_paradigms" => Value::Array(vec![
                    Value::from("目空一些"),
                    Value::from("图像损坏"),
                ]),
            )),
        );

        assert_eq!(
            parse([
                "maa",
                "roguelike",
                "Sarkaz",
                "--mode=1",
                "--start-with-seed=test-seed",
            ])
            .unwrap(),
            default_params.join(object!(
                "theme" => "Sarkaz",
                "mode" => 1,
                "start_with_seed" => "test-seed",
            )),
        );
        assert!(
            Cli::try_parse_from([
                "maa",
                "roguelike",
                "Sarkaz",
                "--mode=1",
                "--start-with-seed",
            ])
            .is_err()
        );
    }
}
