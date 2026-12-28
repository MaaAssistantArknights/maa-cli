use std::collections::BTreeMap;

use anyhow::{Result, bail};
use log::warn;
use maa_json_ext::object;
use maa_types::ClientType;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{MigrationSummary, Override, report_unknown_fields};

pub(super) const EXPECTED: &[&str] = &[
    "Name",
    "IsEnable",
    "UseWeeklySchedule",
    "UseOptionalStage",
    "StagePlan",
    "UseMedicine",
    "MedicineCount",
    "UseStone",
    "StoneCount",
    "EnableTimesLimit",
    "TimesLimit",
    "EnableTargetDrop",
    "DropId",
    "DropCount",
    "Series",
    "UseExpiringMedicine",
    "MedicineExpireDays",
];

/// Fight params; field order matches historical `object!` / `insert!` output for parity.
#[derive(Debug, Serialize)]
struct CliFightParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    medicine: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stone: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    times: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    drops: Option<BTreeMap<String, i32>>,
    series: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    medicine_expire_days: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stage: Option<String>,
    #[serde(rename = "DrGrandet", skip_serializing_if = "Option::is_none")]
    dr_grandet: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    enable: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub(super) struct WpfFightTask {
    name: String,
    is_enable: bool,

    use_weekly_schedule: bool,
    /// Absent when `UseWeeklySchedule` is false in typical GUI exports.
    #[serde(default)]
    weekly_schedule: Option<WpfWeeklySchedule>,
    use_optional_stage: bool,
    stage_plan: WpfStagePlan,

    /// When StagePlan is solely `Annihilation`, pick [`Self::annihilation_stage`] instead.
    #[serde(default)]
    use_custom_annihilation: bool,
    /// Specific annihilation map (`Chernobog@Annihilation`, …); empty when unused.
    #[serde(default)]
    annihilation_stage: String,

    use_medicine: bool,
    medicine_count: i32,
    use_stone: bool,
    stone_count: i32,
    enable_times_limit: bool,
    times_limit: i32,
    enable_target_drop: bool,
    drop_id: String,
    drop_count: i32,
    series: i32,
    use_expiring_medicine: bool,
    medicine_expire_days: i32,
    #[serde(default)]
    is_dr_grandet: bool,

    #[serde(flatten)]
    #[allow(dead_code)]
    unknown: Map<String, Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct WpfWeeklySchedule {
    sunday: bool,
    monday: bool,
    tuesday: bool,
    wednesday: bool,
    thursday: bool,
    friday: bool,
    saturday: bool,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum WpfStagePlan {
    Single(String),
    Many(Vec<String>),
}

pub(super) fn parse(value: Value, warnings: &mut Vec<String>) -> Result<WpfFightTask> {
    if let Some(weekly) = value.get("WeeklySchedule").and_then(Value::as_object) {
        for day in [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ] {
            if !weekly.contains_key(day) {
                warnings.push(format!(
                    "FightTask: missing WeeklySchedule.{day}, using false"
                ));
            }
        }
    }
    let has_plan = value.get("StagePlan").is_some();
    let has_optional = value.get("UseOptionalStage").is_some();
    let has_annihilation = value.get("AnnihilationStage").is_some();
    let mut task: WpfFightTask = serde_json::from_value(value)?;
    if !has_plan {
        task.use_optional_stage = false;
        task.is_enable = false;
    } else if !has_optional {
        task.use_optional_stage =
            matches!(&task.stage_plan, WpfStagePlan::Many(stages) if stages.len() > 1);
    }
    if task.use_weekly_schedule && task.weekly_schedule.is_none() {
        warnings.push(format!(
            "FightTask `{}`: missing WeeklySchedule, ignoring weekly schedule",
            task.name
        ));
        task.use_weekly_schedule = false;
    }
    if task.use_custom_annihilation && !has_annihilation && task.stage_plan.is_sole_annihilation() {
        warnings.push(format!(
            "FightTask `{}`: missing AnnihilationStage, using Annihilation",
            task.name
        ));
        task.use_custom_annihilation = false;
    }
    Ok(task)
}

impl Default for WpfStagePlan {
    fn default() -> Self {
        Self::Single(String::new())
    }
}

impl WpfStagePlan {
    /// GUI annihilation-only plan: a single stage named `Annihilation`.
    fn is_sole_annihilation(&self) -> bool {
        match self {
            Self::Single(stage) => stage == "Annihilation",
            Self::Many(stages) => stages.len() == 1 && stages[0] == "Annihilation",
        }
    }
}

impl WpfFightTask {
    pub(super) fn report_to(&self, summary: &mut MigrationSummary) {
        if !self.is_enable {
            summary.disable_task("FightTask", Some(self.name.clone()));
        }
        report_unknown_fields(
            summary,
            "FightTask",
            Some(self.name.clone()),
            &self.unknown,
            &[],
        );
    }

    /// When StagePlan is solely `Annihilation`, honour UseCustomAnnihilation /
    /// AnnihilationStage; otherwise keep the StagePlan entry as-is.
    fn resolve_stage<'a>(&'a self, stage: &'a str) -> Result<&'a str> {
        if !self.stage_plan.is_sole_annihilation() {
            return Ok(stage);
        }
        if self.use_custom_annihilation {
            if self.annihilation_stage.is_empty() {
                bail!("FightTask UseCustomAnnihilation is true but AnnihilationStage is empty");
            }
            Ok(self.annihilation_stage.as_str())
        } else {
            Ok("Annihilation")
        }
    }

    fn stage_condition(
        stage: &str,
        client: ClientType,
        summary: &mut MigrationSummary,
    ) -> Option<Value> {
        let weekdays = match stage {
            "CE-6" => ["Tue", "Thu", "Sat", "Sun"],
            "AP-5" => ["Mon", "Thu", "Sat", "Sun"],
            "CA-5" => ["Tue", "Wed", "Fri", "Sun"],
            "SK-5" => ["Mon", "Wed", "Fri", "Sat"],
            "PR-A-1" | "PR-A-2" => ["Mon", "Thu", "Fri", "Sun"],
            "PR-B-1" | "PR-B-2" => ["Mon", "Tue", "Fri", "Sat"],
            "PR-C-1" | "PR-C-2" => ["Wed", "Thu", "Sat", "Sun"],
            "PR-D-1" | "PR-D-2" => ["Tue", "Wed", "Sat", "Sun"],
            "LS-6"
            | "Annihilation"
            | "OF-1"
            | "OF-F3"
            | "Chernobog@Annihilation"
            | "LungmenOutskirts@Annihilation"
            | "LungmenDowntown@Annihilation" => return None,
            _ => {
                return Self::schedule_or_always(
                    stage,
                    crate::activity::load_side_story_stage_schedule(ClientType::Official, stage),
                    summary,
                );
            }
        };
        let zone = ClientType::Official.server_time_zone();
        let timezone: Value = if zone == client.server_time_zone() {
            "Game".into()
        } else {
            zone.into()
        };
        Some(object!(
            "weekdays" => weekdays.to_vec(),
            "timezone" => timezone,
        ))
    }

    fn schedule_or_always(
        stage: &str,
        schedule: Result<Option<crate::activity::SideStorySchedule>>,
        summary: &mut MigrationSummary,
    ) -> Option<Value> {
        match schedule {
            Ok(Some(schedule)) => Some(object!(
                "date_from" => schedule.start.to_string(),
                "date_until" => schedule.end.to_string(),
                "timezone" => schedule.timezone,
            )),
            Ok(None) => {
                warn!(
                    "FightTask stage `{stage}` has no known open schedule; treating it as always open"
                );
                None
            }
            Err(err) => {
                let message =
                    format!("FightTask stage `{stage}`: {err:#}. Treating it as always open");
                warn!("{message}");
                summary.warnings.push(message);
                None
            }
        }
    }
}

impl From<&WpfFightTask> for CliFightParams {
    fn from(task: &WpfFightTask) -> Self {
        CliFightParams {
            medicine: task.use_medicine.then_some(task.medicine_count),
            stone: task.use_stone.then(|| {
                let count = task.stone_count;
                warn!(
                    "FightTask enables stone={count}; this setting may consume Originite Prime (源石)"
                );
                count
            }),
            times: task.enable_times_limit.then_some(task.times_limit),
            drops: task
                .enable_target_drop
                .then(|| BTreeMap::from([(task.drop_id.clone(), task.drop_count)])),
            // Scheduled stages historically override the GUI series with zero.
            series: if task.use_weekly_schedule || task.use_optional_stage { 0 } else { task.series },
            medicine_expire_days: task
                .use_expiring_medicine
                .then_some(task.medicine_expire_days),
            stage: None,
            dr_grandet: task.is_dr_grandet.then_some(true),
            enable: (!task.is_enable).then_some(false),
        }
    }
}

impl From<&WpfWeeklySchedule> for Value {
    fn from(schedule: &WpfWeeklySchedule) -> Self {
        let days = [
            (schedule.sunday, "Sun"),
            (schedule.monday, "Mon"),
            (schedule.tuesday, "Tue"),
            (schedule.wednesday, "Wed"),
            (schedule.thursday, "Thu"),
            (schedule.friday, "Fri"),
            (schedule.saturday, "Sat"),
        ];

        let weekdays: Vec<_> = days
            .into_iter()
            .filter_map(|(enabled, day)| enabled.then_some(day))
            .collect();

        object!("weekdays" => weekdays, "timezone" => "Local")
    }
}

impl<'a> TryFrom<&'a WpfStagePlan> for &'a str {
    type Error = anyhow::Error;

    fn try_from(plan: &'a WpfStagePlan) -> Result<&'a str> {
        match plan {
            WpfStagePlan::Single(stage) => Ok(stage.as_str()),
            WpfStagePlan::Many(stages) if stages.len() == 1 => Ok(stages[0].as_str()),
            WpfStagePlan::Many(_) => {
                bail!(
                    "FightTask StagePlan must be a single stage string when UseOptionalStage is false, \
                     got a string array; enable UseOptionalStage for multiple stages"
                )
            }
        }
    }
}

impl<'a> TryFrom<&'a WpfStagePlan> for Vec<&'a str> {
    type Error = anyhow::Error;

    fn try_from(plan: &'a WpfStagePlan) -> Result<Vec<&'a str>> {
        match plan {
            WpfStagePlan::Many(stages) => {
                if stages.is_empty() {
                    bail!(
                        "FightTask StagePlan must be a non-empty string array when UseOptionalStage is true"
                    );
                }
                Ok(stages.iter().map(String::as_str).collect())
            }
            WpfStagePlan::Single(_) => {
                bail!(
                    "FightTask StagePlan must be a string array when UseOptionalStage is true, got a string"
                )
            }
        }
    }
}

impl WpfFightTask {
    pub(super) fn to_cli_task(
        &self,
        client: ClientType,
        summary: &mut MigrationSummary,
    ) -> Result<Value> {
        let mut params = CliFightParams::from(self);
        let weekly = self
            .weekly_schedule
            .as_ref()
            .filter(|_| self.use_weekly_schedule)
            .map(Value::from);
        let stages = if self.use_optional_stage {
            Vec::<&str>::try_from(&self.stage_plan)?
        } else {
            vec![<&str>::try_from(&self.stage_plan)?]
        };

        let mut overrides = Vec::new();
        for stage in stages {
            let stage = self.resolve_stage(stage)?;
            let open = if self.use_optional_stage {
                Self::stage_condition(stage, client, summary)
            } else {
                None
            };
            let condition = match (weekly.clone(), open) {
                (Some(week), Some(open)) => object!("all" => vec![week, open]),
                (Some(condition), None) | (None, Some(condition)) => condition,
                (None, None) => {
                    params.stage = Some(stage.to_owned());
                    break;
                }
            };
            overrides.push(Override {
                condition,
                params: object!("stage" => stage),
            });
        }
        let has_fallback = params.stage.is_some();
        super::scheduled_task("Fight", &self.name, params, overrides, has_fallback)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::{
        super::{WpfConfig, migrate},
        *,
    };

    fn fight_profile(extra: serde_json::Value) -> WpfConfig {
        let mut task = serde_json::json!({
            "$type": "FightTask",
            "Name": "剿灭",
            "IsEnable": true,
            "UseMedicine": false,
            "MedicineCount": 0,
            "UseStone": false,
            "StoneCount": 0,
            "EnableTargetDrop": false,
            "DropId": "",
            "DropCount": 0,
            "EnableTimesLimit": false,
            "TimesLimit": 0,
            "Series": 0,
            "UseExpiringMedicine": false,
            "MedicineExpireDays": 2,
            "UseOptionalStage": false,
            "UseWeeklySchedule": false,
            "StagePlan": ["Annihilation"],
        });
        if let Some(obj) = extra.as_object()
            && let Some(task_obj) = task.as_object_mut()
        {
            for (key, value) in obj {
                task_obj.insert(key.clone(), value.clone());
            }
        }
        serde_json::from_value(serde_json::json!({
            "TaskQueue": [task],
            "Gui": {},
        }))
        .unwrap()
    }

    #[test]
    fn activity_schedule_condition_keeps_start_and_end() {
        use jiff::civil::date;

        let schedule = crate::activity::SideStorySchedule {
            start: date(2026, 1, 1).at(16, 0, 0, 0),
            end: date(2026, 1, 15).at(3, 59, 59, 0),
            timezone: 8,
        };
        let condition = WpfFightTask::schedule_or_always(
            "EX-9",
            Ok(Some(schedule)),
            &mut MigrationSummary::default(),
        );
        assert_eq!(
            condition,
            Some(serde_json::json!({
                "date_from": "2026-01-01T16:00:00", "date_until": "2026-01-15T03:59:59", "timezone": 8,
            }))
        );
    }

    #[test]
    fn custom_annihilation_uses_annihilation_stage() {
        let config = fight_profile(serde_json::json!({
            "UseCustomAnnihilation": true,
            "AnnihilationStage": "LungmenDowntown@Annihilation",
        }));
        let (cli, summary) = migrate(config, None).unwrap();
        assert!(
            !summary
                .skipped_fields
                .iter()
                .any(|f| f.field == "UseCustomAnnihilation" || f.field == "AnnihilationStage")
        );
        assert_eq!(
            cli["tasks"][0].get("params").and_then(|p| p.get("stage")),
            Some(&serde_json::json!("LungmenDowntown@Annihilation"))
        );
    }

    #[test]
    fn custom_annihilation_off_keeps_annihilation() {
        let config = fight_profile(serde_json::json!({
            "UseCustomAnnihilation": false,
            "AnnihilationStage": "LungmenDowntown@Annihilation",
        }));
        let (cli, _) = migrate(config, None).unwrap();
        assert_eq!(
            cli["tasks"][0].get("params").and_then(|p| p.get("stage")),
            Some(&serde_json::json!("Annihilation"))
        );
    }

    #[test]
    fn custom_annihilation_true_requires_stage() {
        let config = fight_profile(serde_json::json!({
            "UseCustomAnnihilation": true,
            "AnnihilationStage": "",
        }));
        let err = migrate(config, None).unwrap_err();
        assert!(
            err.to_string().contains("AnnihilationStage is empty"),
            "{err}"
        );
    }

    #[test]
    fn simple_single_stage_with_shared_params() {
        let config = fight_profile(serde_json::json!({
            "Name": "理智",
            "StagePlan": "CE-6",
            "UseMedicine": true,
            "MedicineCount": 999,
            "UseStone": true,
            "StoneCount": 1,
            "EnableTimesLimit": true,
            "TimesLimit": 5,
            "EnableTargetDrop": true,
            "DropId": "30012",
            "DropCount": 9,
            "Series": 1,
            "UseExpiringMedicine": true,
            "MedicineExpireDays": 2,
        }));
        let (cli, summary) = migrate(config, None).unwrap();
        assert!(summary.is_empty());
        assert_eq!(
            cli["tasks"][0],
            serde_json::json!({
                "type": "Fight",
                "name": "理智",
                "params": {
                    "medicine": 999,
                    "stone": 1,
                    "times": 5,
                    "drops": { "30012": 9 },
                    "series": 1,
                    "medicine_expire_days": 2,
                    "stage": "CE-6",
                }
            })
        );
    }

    #[test]
    fn optional_stages_stop_at_the_first_always_open_stage() {
        let config = fight_profile(serde_json::json!({
            "UseOptionalStage": true, "StagePlan": ["CE-6", "LS-6", "AP-5"],
        }));
        let (cli, _) = migrate(config, None).unwrap();
        let task = &cli["tasks"][0];
        assert!(task.get("if").is_none());
        assert_eq!(task["params"]["stage"], "LS-6");
        assert_eq!(
            task["overrides"],
            serde_json::json!([{
                "if":{"weekdays":["Tue","Thu","Sat","Sun"],"timezone":"Game"}, "params":{"stage":"CE-6"}
            }])
        );
    }

    #[test]
    fn weekly_schedule_and_stage_openings() {
        let weekly = serde_json::json!({"weekdays":["Sun"],"timezone":"Local"});
        for optional in [false, true] {
            let mut config = fight_profile(serde_json::json!({
                "UseWeeklySchedule":true, "UseOptionalStage": optional, "WeeklySchedule":{"Sunday":true},
                "StagePlan": if optional {vec!["CE-6","AP-5"]} else {vec!["LS-6"]}, "Series":2,
            }));
            config.gui =
                serde_json::from_value(serde_json::json!({"RuntimeSettings":{"ClientType":"JP"}}))
                    .unwrap();
            let (cli, _) = migrate(config, None).unwrap();
            let task = &cli["tasks"][0];
            assert_eq!(task["params"]["series"], 0);
            if optional {
                let conditions = &task["if"]["any"];
                assert_eq!(conditions[0]["all"][0], weekly);
                assert_eq!(conditions[0]["all"][1]["timezone"], 4);
                for (i, stage) in ["CE-6", "AP-5"].iter().enumerate() {
                    assert_eq!(task["overrides"][i]["if"], conditions[i]);
                    assert_eq!(task["overrides"][i]["params"]["stage"], *stage);
                }
            } else {
                assert_eq!(task["if"], weekly);
                assert_eq!(task["params"]["stage"], "LS-6");
                assert!(task.get("overrides").is_none());
            }
        }
    }

    #[test]
    fn disabled_fight_sets_enable_false() {
        let config = fight_profile(serde_json::json!({
            "IsEnable": false,
            "StagePlan": "LS-6",
        }));
        let (cli, summary) = migrate(config, None).unwrap();
        assert_eq!(summary.disabled_tasks.len(), 1);
        assert_eq!(
            cli["tasks"][0].pointer("/params/enable"),
            Some(&serde_json::json!(false))
        );
    }

    #[test]
    fn stage_plan_validation_errors() {
        let err = migrate(
            fight_profile(serde_json::json!({
                "UseOptionalStage": false,
                "StagePlan": ["A", "B"],
            })),
            None,
        )
        .unwrap_err();
        assert!(err.to_string().contains("string array"), "{err}");

        let err = migrate(
            fight_profile(serde_json::json!({
                "UseOptionalStage": true,
                "StagePlan": "CE-6",
            })),
            None,
        )
        .unwrap_err();
        assert!(err.to_string().contains("string array"), "{err}");

        let err = migrate(
            fight_profile(serde_json::json!({
                "UseOptionalStage": true,
                "StagePlan": [],
            })),
            None,
        )
        .unwrap_err();
        assert!(err.to_string().contains("non-empty"), "{err}");
    }

    #[test]
    fn missing_weekly_schedule_keeps_the_stage_and_warns() -> Result<()> {
        let (cli, summary) = migrate(
            fight_profile(serde_json::json!({
                "UseWeeklySchedule": true,
                "StagePlan": "LS-6",
            })),
            None,
        )?;
        assert_eq!(cli["tasks"][0]["params"]["stage"], "LS-6");
        assert!(summary.to_string().contains("missing WeeklySchedule"));
        Ok(())
    }
}
