use maa_task_params::{Count, Series, fight};

fn parse_drop(drop: &str) -> Result<(String, Count), String> {
    let (id, count) = drop.split_once('=').ok_or("expected item_id=count")?;
    let count = count
        .parse()
        .map_err(|e| format!("invalid drop count: {e}"))?;
    Ok((id.to_owned(), count))
}

#[derive(clap::Args)]
pub struct FightParams {
    /// Stage to fight, e.g. 1-7, leave empty to fight current/last stage
    stage: Option<String>,
    #[clap(short, long)]
    /// Maximum number of medicine (Sanity Potion) used to fight, default to 0
    medicine: Option<Count>,
    #[clap(long, conflicts_with = "expiring_medicine")]
    /// Use medicine expiring within the given number of days, 0 disables expiring medicine
    medicine_expire_days: Option<Count>,
    #[clap(long, hide = true)]
    /// Deprecated: number of expiring medicine used to fight, default to 0
    expiring_medicine: Option<i32>,
    #[clap(long)]
    /// Number of stone (Originite Prime) used to fight, default to 0
    stone: Option<Count>,
    #[clap(long)]
    /// Exit after fighting given times, default to infinite
    times: Option<Count>,
    #[clap(short = 'D', long, value_parser = parse_drop)]
    /// Exit after collecting given number of drops, default to no limit
    ///
    /// Example: `-D30012=100` to exit after get 100 Orirock Cube,
    /// 30012 is the item ID of Orirock Cube, you can find it at `item_index.json`.
    /// You can specify multiple drops, by repeating this option,
    /// e.g. `-D30012=100 -D30011=100` to exit after get 100 Orirock or 100 Orirock Cube.
    drops: Vec<(String, Count)>,
    #[clap(long, allow_negative_numbers = true)]
    /// Repeat times of single proxy combat (-1 ~ 10), default to 1
    ///
    /// - -1: disable switching series,
    /// - 0: automatically switch to the maximum number of series currently available, if the
    ///   current sanity is less than the maximum, select the minimum number of times available,
    /// - 1 ~ 10: use the specified number of times (default to 1).
    ///
    /// Clients with older resources only accept -1 ~ 6.
    series: Option<Series>,
    #[clap(long)]
    /// Whether to use Originites like Dr. Grandet
    ///
    /// In DrGrandet mode, Wait in the using Originites confirmation screen until
    /// the 1 point of sanity has been restored and then immediately use the Originite.
    dr_grandet: bool,
}

impl super::Preset for FightParams {
    type Resolved = fight::Resolved;

    async fn into_resolved(self, _: &super::PresetContext<'_>) -> anyhow::Result<Self::Resolved> {
        if self.expiring_medicine.is_some() {
            log::warn!("--expiring-medicine is deprecated; use --medicine-expire-days instead");
        }

        Ok(fight::Resolved {
            stage: Some(self.stage.unwrap_or_default()),
            dr_grandet: Some(self.dr_grandet),
            medicine: self.medicine,
            medicine_expire_days: self.medicine_expire_days,
            expiring_medicine: self.expiring_medicine,
            stone: self.stone,
            times: self.times,
            series: self.series,
            drops: (!self.drops.is_empty()).then(|| self.drops.into_iter().collect()),
            enable: None,
            extra: serde_json::Map::new(),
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
    fn parse_fight_params() {
        fn parse<I, T>(args: I) -> anyhow::Result<Value>
        where
            I: IntoIterator<Item = T>,
            T: Into<std::ffi::OsString> + Clone,
        {
            let command = Cli::try_parse_from(args)?.command;
            match command {
                Command::Fight { params, .. } => super::super::params(params),
                _ => panic!("Not a Fight command"),
            }
        }

        let default_params = object!(
            "client_type" => "Official",
            "server" => "CN",
            "stage" => "",
            "DrGrandet" => false,
        );

        assert_eq!(parse(["maa", "fight"]).unwrap(), default_params.clone());

        assert_eq!(
            parse(["maa", "fight", "1-7", "-m1", "-D30012=100",]).unwrap(),
            default_params.join(object!(
                "stage" => "1-7",
                "medicine" => 1,
                "drops" => object!("30012" => 100),
            ))
        );

        assert_eq!(
            parse(["maa", "fight", "1-7", "-m1", "-D30011=100", "-D30012=100",]).unwrap(),
            default_params.join(object!(
                "stage" => "1-7",
                "medicine" => 1,
                "drops" => object!(
                    "30011" => 100,
                    "30012" => 100,
                ),
            ))
        );

        assert_eq!(
            parse([
                "maa",
                "fight",
                "1-7",
                "--series=6",
                "--expiring-medicine=100",
                "--stone=10",
                "--dr-grandet",
            ])
            .unwrap(),
            default_params.join(object!(
                "stage" => "1-7",
                "expiring_medicine" => 100,
                "stone" => 10,
                "series" => 6,
                "DrGrandet" => true,
            ))
        );

        assert_eq!(
            parse([
                "maa",
                "fight",
                "1-7",
                "--medicine=5",
                "--medicine-expire-days=2",
                "--series=10",
            ])
            .unwrap(),
            default_params.join(object!(
                "stage" => "1-7",
                "medicine" => 5,
                "medicine_expire_days" => 2,
                "series" => 10,
            ))
        );

        assert_eq!(
            parse(["maa", "fight", "--series", "-1"]).unwrap()["series"],
            -1,
        );
        for invalid in ["--series=11", "--medicine=-1", "-D30011=-1"] {
            assert!(parse(["maa", "fight", invalid]).is_err());
        }
        assert!(
            parse([
                "maa",
                "fight",
                "--expiring-medicine=5",
                "--medicine-expire-days=2"
            ])
            .is_err()
        );
        assert!(parse(["maa", "fight", "1-7", "-D30012=100", "-D30011"]).is_err());
    }

    #[test]
    fn expiring_medicine_is_hidden_from_help() {
        let mut command = <crate::command::Cli as clap::CommandFactory>::command();
        let fight = command.find_subcommand_mut("fight").unwrap();
        let help = fight.render_help().to_string();

        assert!(!help.contains("--expiring-medicine"));
        assert!(help.contains("--medicine-expire-days"));
    }
}
