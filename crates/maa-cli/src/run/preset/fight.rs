use anyhow::{Context, bail};
use maa_json_ext::{Value, insert, object};

use crate::config::task::ClientType;

#[derive(clap::Args)]
pub struct FightParams {
    /// Stage to fight, e.g. 1-7, leave empty to fight current/last stage
    stage: Option<String>,
    #[clap(short, long)]
    /// Maximum number of medicine (Sanity Potion) used to fight, default to 0
    medicine: Option<i32>,
    #[clap(long, conflicts_with = "expiring_medicine")]
    /// Use medicine expiring within the given number of days, 0 disables expiring medicine
    medicine_expire_days: Option<i32>,
    #[clap(long, hide = true)]
    /// Deprecated: number of expiring medicine used to fight, default to 0
    expiring_medicine: Option<i32>,
    #[clap(long)]
    /// Number of stone (Originite Prime) used to fight, default to 0
    stone: Option<i32>,
    #[clap(long)]
    /// Exit after fighting given times, default to infinite
    times: Option<i32>,
    #[clap(short = 'D', long, action = clap::ArgAction::Append)]
    /// Exit after collecting given number of drops, default to no limit
    ///
    /// Example: `-D30012=100` to exit after get 100 Orirock Cube,
    /// 30012 is the item ID of Orirock Cube, you can find it at `item_index.json`.
    /// You can specify multiple drops, by repeating this option,
    /// e.g. `-D30012=100 -D30011=100` to exit after get 100 Orirock or 100 Orirock Cube.
    drops: Vec<String>,
    #[clap(long)]
    /// Repeat times of single proxy combat (-1 ~ 10), default to 1
    ///
    /// - -1: disable switching series,
    /// - 0: automatically switch to the maximum number of series currently available, if the
    ///   current sanity is less than the maximum, select the minimum number of times available,
    /// - 1 ~ 10: use the specified number of times (default to 1).
    ///
    /// Clients with older resources only accept -1 ~ 6.
    series: Option<i32>,
    #[clap(long)]
    /// Whether report drops to the Penguin Statistics
    report_to_penguin: bool,
    #[clap(long)]
    /// Penguin Statistics ID to report drops, leave empty to report anonymously
    penguin_id: Option<String>,
    #[clap(long)]
    /// Whether report drops to the yituliu
    report_to_yituliu: bool,
    #[clap(long)]
    /// Yituliu ID to report drops, leave empty to report anonymously
    yituliu_id: Option<String>,
    #[clap(long)]
    /// Client type used to restart the game client if game crashed
    client_type: Option<ClientType>,
    #[clap(long)]
    /// Whether to use Originites like Dr. Grandet
    ///
    /// In DrGrandet mode, Wait in the using Originites confirmation screen until
    /// the 1 point of sanity has been restored and then immediately use the Originite.
    dr_grandet: bool,
}

impl super::ToTaskType for FightParams {
    fn to_task_type(&self) -> super::TaskType {
        super::TaskType::Fight
    }
}

impl super::IntoOverrides for FightParams {
    fn into_overrides(self) -> anyhow::Result<Value> {
        if self.expiring_medicine.is_some() {
            log::warn!(
                "--expiring-medicine is deprecated; use --medicine together with --medicine-expire-days instead"
            );
        }

        let mut params = object!(
            "stage" => self.stage.unwrap_or_default(),
            "DrGrandet" => self.dr_grandet
        );

        // Fight conditions - optional parameters
        insert!(params,
            "medicine" => @if_some self.medicine,
            "medicine_expire_days" => @if_some self.medicine_expire_days,
            "expiring_medicine" => @if_some self.expiring_medicine,
            "stone" => @if_some self.stone,
            "times" => @if_some self.times,
            "series" => @if_some self.series
        );

        // Drops handling
        let drops = self.drops;
        if !drops.is_empty() {
            let mut drop_map = serde_json::Map::new();

            for drop in drops {
                let mut parts = drop.split('=');
                let item_id = parts.next();
                let count = parts.next();

                match (item_id, count) {
                    (Some(item_id), Some(count)) => {
                        let count: i32 = count
                            .parse()
                            .with_context(|| format!(" Failed to parse drop count: {count}"))?;

                        drop_map.insert(item_id.to_owned(), count.into());
                    }
                    _ => {
                        bail!("Invalid drop format: {}", drop)
                    }
                }
            }

            insert!(params, "drops" => Value::Object(drop_map));
        }

        // Penguin Statistics reporting
        if self.report_to_penguin {
            insert!(params,
                "report_to_penguin" => true,
                "penguin_id" => @if_some self.penguin_id
            );
        }

        // Yituliu reporting
        if self.report_to_yituliu {
            insert!(params,
                "report_to_yituliu" => true,
                "yituliu_id" => @if_some self.yituliu_id
            );
        }

        // Client type
        if let Some(client_type) = self.client_type {
            insert!(params,
                "client_type" => client_type.to_str(),
                "server" => @if_some client_type.server_report()
            );
        }

        Ok(params)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_json_ext::MapOps;

    use super::*;
    use crate::command::{Command, parse_from};

    #[test]
    fn parse_fight_params() {
        fn parse<I, T>(args: I) -> anyhow::Result<Value>
        where
            I: IntoIterator<Item = T>,
            T: Into<std::ffi::OsString> + Clone,
        {
            let command = parse_from(args).command;
            match command {
                Command::Fight { params, .. } => {
                    use super::super::{IntoOverrides, TaskType, ToTaskType};
                    assert_eq!(params.to_task_type(), TaskType::Fight);
                    params.into_overrides()
                }
                _ => panic!("Not a Fight command"),
            }
        }

        let default_params = object!(
            "stage" => "",
            "DrGrandet" => false,
        );

        assert_eq!(parse(["maa", "fight"]).unwrap(), default_params.clone());

        assert_eq!(
            parse([
                "maa",
                "fight",
                "1-7",
                "-m1",
                "-D30012=100",
                "--report-to-penguin",
                "--penguin-id=123456789",
                "--report-to-yituliu",
                "--yituliu-id=123456789",
                "--client-type=YoStarJP",
            ])
            .unwrap(),
            default_params.join(object!(
                "stage" => "1-7",
                "medicine" => 1,
                "drops" => object!("30012" => 100),
                "report_to_penguin" => true,
                "penguin_id" => "123456789",
                "report_to_yituliu" => true,
                "yituliu_id" => "123456789",
                "client_type" => "YoStarJP",
                "server" => "JP",
            ))
        );

        assert_eq!(
            parse([
                "maa",
                "fight",
                "1-7",
                "-m1",
                "-D30011=100",
                "-D30012=100",
                "--client-type=YoStarJP",
            ])
            .unwrap(),
            default_params.join(object!(
                "stage" => "1-7",
                "medicine" => 1,
                "drops" => object!(
                    "30011" => 100,
                    "30012" => 100,
                ),
                "client_type" => "YoStarJP",
                "server" => "JP",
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
            object!(
                "stage" => "1-7",
                "expiring_medicine" => 100,
                "stone" => 10,
                "series" => 6,
                "DrGrandet" => true,
            )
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

        assert!(
            <crate::command::Cli as clap::Parser>::try_parse_from([
                "maa",
                "fight",
                "--expiring-medicine=5",
                "--medicine-expire-days=2",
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
