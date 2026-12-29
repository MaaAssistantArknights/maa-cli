use clap::builder::{PossibleValuesParser, TypedValueParser};
use color_print::cstr;
use maa_task_params::{
    Count, IncrementMode, Reclamation, ReclamationMode, ReclamationTheme, reclamation,
};

#[derive(clap::Args)]
pub struct ReclamationParams {
    /// Theme of the reclamation algorithm
    ///
    /// - Tales: Tales Within the Sand
    #[arg(value_parser = PossibleValuesParser::new(["Tales"]).try_map(|s| s.parse::<ReclamationTheme>()))]
    theme: ReclamationTheme,
    #[arg(short = 'm', long, default_value = "1",
        value_parser = PossibleValuesParser::new(["0", "1"]).try_map(|s| s.parse::<ReclamationMode>()),
        help = "Reclamation Algorithm task mode, 0 or 1",
        long_help = cstr!(
        r#"Reclamation Algorithm task mode

        0: farm prosperity points by repeatedly entering and exiting stages.
            <bold>This task mode should only be used when no save exists.</bold>
            <red><bold>Using it with an active save may result in losing your progress.</bold></red>
        1: farm prosperity points by crafting tools.
            <bold>This task mode should only be used when you already have a save and can craft certain tools.</bold>
            <bold>It is recommend to start task from a new calculation day.</bold>
            <red><bold>Using it may result in losing your progress after last calculation day.</bold></red>
    "#))]
    mode: ReclamationMode,
    /// Name of tool to craft in mode 1
    #[arg(short = 'C', long, default_value = "荧光棒")]
    tools_to_craft: Vec<String>,
    /// Method to interactive with the add button when increasing the crafting quantity
    ///
    /// 0: increase the number by clicking the button.
    /// 1: increase the number by holding the button.
    #[arg(
        long,
        alias = "increase-mode",
        default_value = "0",
        verbatim_doc_comment
    )]
    increment_mode: IncrementMode,
    /// Number of batches in each game run, with each batch containing 99 items
    #[arg(long, default_value = "16")]
    num_craft_batches: Count,
}

impl super::Preset for ReclamationParams {
    type Resolved = Reclamation;

    async fn into_resolved(self, _: &super::PresetContext<'_>) -> anyhow::Result<Self::Resolved> {
        let craft = self.mode == ReclamationMode::InSave;
        Ok(Reclamation {
            enable: None,
            scenario: reclamation::Scenario::new(self.theme, self.mode)
                .map_err(anyhow::Error::msg)?,
            tools_to_craft: craft.then_some(self.tools_to_craft),
            increment_mode: craft.then_some(self.increment_mode),
            num_craft_batches: craft.then_some(self.num_craft_batches),
            clear_store: None,
            extra: serde_json::Map::new(),
        })
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_json_ext::{MapOps, object};
    use serde_json::Value;

    #[test]
    fn reject_unsupported_preset_values() {
        use clap::Parser;

        use crate::command::Cli;
        assert!(Cli::try_parse_from(["maa", "reclamation", "RelaunchAnchor"]).is_err());
        for invalid in ["-m16", "--increment-mode=2", "--num-craft-batches=-1"] {
            assert!(Cli::try_parse_from(["maa", "reclamation", "Tales", invalid]).is_err());
        }
    }

    #[test]
    fn parse_reclamation_params() {
        fn parse<I, T>(args: I) -> Value
        where
            I: IntoIterator<Item = T>,
            T: Into<std::ffi::OsString> + Clone,
        {
            let command = crate::command::parse_from(args).command;
            match command {
                crate::Command::Reclamation { params, .. } => super::super::params(params).unwrap(),
                _ => panic!("Not a Reclamation command"),
            }
        }

        let base_params = object!("theme" => "Tales", "mode" => 1);

        assert_eq!(
            parse(["maa", "reclamation", "Tales"]),
            base_params.join(object!(
                "tools_to_craft" => ["荧光棒"],
                "increment_mode" => 0,
                "num_craft_batches" => 16,
            )),
        );
        assert_eq!(
            parse(["maa", "reclamation", "Tales", "-m0"]),
            base_params.join(object!("mode" => 0)),
        );

        let custom_params = base_params.join(object!(
            "mode" => 1,
            "tools_to_craft" => ["Foo", "Bar"],
            "increment_mode" => 1,
            "num_craft_batches" => 32,
        ));
        assert_eq!(
            parse([
                "maa",
                "reclamation",
                "Tales",
                "-m1",
                "-CFoo",
                "-CBar",
                "--increment-mode=1",
                "--num-craft-batches=32"
            ]),
            custom_params,
        );
        assert_eq!(
            parse([
                "maa",
                "reclamation",
                "Tales",
                "-m1",
                "-CFoo",
                "-CBar",
                "--increase-mode=1",
                "--num-craft-batches=32"
            ]),
            custom_params,
        );
    }
}
