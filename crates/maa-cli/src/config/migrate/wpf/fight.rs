use std::collections::BTreeMap;

use anyhow::{Context, Result, bail};
use jiff::civil::Weekday;
use log::warn;
use maa_types::{ClientType, TaskType};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{MigrationSummary, report_unknown_fields};
use crate::legacy::task::{Condition, TimeOffset};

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

/// maa-cli Fight task shape written by migration.
#[derive(Debug, Serialize)]
pub(super) struct CliFightTask {
    #[serde(rename = "type")]
    task_type: TaskType,
    #[serde(skip_serializing_if = "str::is_empty")]
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    params: Option<CliFightParams>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    variants: Vec<CliFightVariant>,
}

#[derive(Debug, Serialize)]
struct CliFightVariant {
    condition: Condition,
    params: CliFightParams,
}

/// Fight params; field order matches historical `object!` / `insert!` output for parity.
#[derive(Clone, Debug, Default, Serialize)]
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

impl CliFightParams {
    fn is_empty(&self) -> bool {
        self.medicine.is_none()
            && self.stone.is_none()
            && self.times.is_none()
            && self.drops.is_none()
            && self.series == i32::default()
            && self.medicine_expire_days.is_none()
            && self.stage.is_none()
            && self.dr_grandet.is_none()
            && self.enable.is_none()
    }

    fn stage_only(stage: &str) -> Self {
        Self {
            stage: Some(stage.to_string()),
            ..Self::default()
        }
    }
}

/// WPF GUI `FightTask` (`$type = "FightTask"`).
///
/// Deserialized from the GUI task queue; converts into [`CliFightTask`] /
/// [`Value`]. Unmapped keys are collected in `unknown`.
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

    /// Build the open-condition for a fight stage name.
    ///
    /// - Resource stages with a weekly rotation → `Weekday` (server timezone Official)
    /// - Permanent stages (mainline, annihilation, LS-6, OF-*) → `Always`
    /// - Side-story stages listed in `StageActivityV2.json` → `DateTime` with that activity's open
    ///   window (and timezone) from the resource file
    fn stage_condition(stage: &str, summary: &mut MigrationSummary) -> Condition {
        use Weekday::*;
        match stage {
            // 资源本 / 芯片本（同开放日合并）
            "CE-6" => Condition::Weekday {
                weekdays: vec![Tuesday, Thursday, Saturday, Sunday],
                timezone: TimeOffset::Client(ClientType::Official),
            },
            "AP-5" => Condition::Weekday {
                weekdays: vec![Monday, Thursday, Saturday, Sunday],
                timezone: TimeOffset::Client(ClientType::Official),
            },
            "CA-5" => Condition::Weekday {
                weekdays: vec![Tuesday, Wednesday, Friday, Sunday],
                timezone: TimeOffset::Client(ClientType::Official),
            },
            "SK-5" => Condition::Weekday {
                weekdays: vec![Monday, Wednesday, Friday, Saturday],
                timezone: TimeOffset::Client(ClientType::Official),
            },
            "PR-A-1" | "PR-A-2" => Condition::Weekday {
                weekdays: vec![Monday, Thursday, Friday, Sunday],
                timezone: TimeOffset::Client(ClientType::Official),
            },
            "PR-B-1" | "PR-B-2" => Condition::Weekday {
                weekdays: vec![Monday, Tuesday, Friday, Saturday],
                timezone: TimeOffset::Client(ClientType::Official),
            },
            "PR-C-1" | "PR-C-2" => Condition::Weekday {
                weekdays: vec![Wednesday, Thursday, Saturday, Sunday],
                timezone: TimeOffset::Client(ClientType::Official),
            },
            "PR-D-1" | "PR-D-2" => Condition::Weekday {
                weekdays: vec![Tuesday, Wednesday, Saturday, Sunday],
                timezone: TimeOffset::Client(ClientType::Official),
            },
            // 永久开启（含指定剿灭图）
            "LS-6"
            | "Annihilation"
            | "OF-1"
            | "OF-F3"
            | "Chernobog@Annihilation"
            | "LungmenOutskirts@Annihilation"
            | "LungmenDowntown@Annihilation" => Condition::Always,
            _ => Self::schedule_or_always(
                stage,
                crate::activity::load_side_story_stage_schedule(ClientType::Official, stage),
                summary,
            ),
        }
    }

    fn schedule_or_always(
        stage: &str,
        schedule: Result<Option<crate::activity::SideStorySchedule>>,
        summary: &mut MigrationSummary,
    ) -> Condition {
        match schedule {
            Ok(Some(schedule)) => Self::activity_schedule_condition(schedule),
            Ok(None) => {
                warn!(
                    "FightTask stage `{stage}` has no known open schedule; treating it as always open"
                );
                Condition::Always
            }
            Err(err) => {
                let message =
                    format!("FightTask stage `{stage}`: {err:#}. Treating it as always open");
                warn!("{message}");
                summary.warnings.push(message);
                Condition::Always
            }
        }
    }

    fn activity_schedule_condition(schedule: crate::activity::SideStorySchedule) -> Condition {
        Condition::DateTime {
            start: Some(schedule.start),
            end: Some(schedule.end),
            timezone: TimeOffset::TimeZone(schedule.timezone),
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
            series: task.series,
            medicine_expire_days: task
                .use_expiring_medicine
                .then_some(task.medicine_expire_days),
            stage: None,
            dr_grandet: task.is_dr_grandet.then_some(true),
            enable: None,
        }
    }
}

impl From<&WpfWeeklySchedule> for Condition {
    fn from(schedule: &WpfWeeklySchedule) -> Self {
        let days = [
            (schedule.sunday, Weekday::Sunday),
            (schedule.monday, Weekday::Monday),
            (schedule.tuesday, Weekday::Tuesday),
            (schedule.wednesday, Weekday::Wednesday),
            (schedule.thursday, Weekday::Thursday),
            (schedule.friday, Weekday::Friday),
            (schedule.saturday, Weekday::Saturday),
        ];

        let weekdays: Vec<Weekday> = days
            .into_iter()
            .filter_map(|(enabled, day)| enabled.then_some(day))
            .collect();

        Condition::Weekday {
            weekdays,
            timezone: TimeOffset::Local,
        }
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
    pub(super) fn to_cli_task(&self, summary: &mut MigrationSummary) -> Result<CliFightTask> {
        // Shared fight options (medicine, stone, expire days, ...) belong on the task.
        // Variants only carry stage selection / open-condition params.
        let shared_params = CliFightParams::from(self);

        let mut item = match (self.use_weekly_schedule, self.use_optional_stage) {
            // No variants: StagePlan must be a single stage.
            (false, false) => {
                let stage: &str = (&self.stage_plan).try_into()?;
                let stage = self.resolve_stage(stage)?;
                let mut params = shared_params;
                params.stage = Some(stage.to_string());
                CliFightTask {
                    task_type: TaskType::Fight,
                    name: self.name.clone(),
                    params: Some(params),
                    variants: Vec::new(),
                }
            }
            // One variant gated by weekly schedule; StagePlan must be a single stage.
            (true, false) => {
                let stage: &str = (&self.stage_plan).try_into()?;
                let stage = self.resolve_stage(stage)?;
                let weekly = Condition::from(self.weekly_schedule.as_ref().context(
                    "FightTask UseWeeklySchedule is true but WeeklySchedule is missing or invalid",
                )?);
                CliFightTask {
                    task_type: TaskType::Fight,
                    name: self.name.clone(),
                    params: (!shared_params.is_empty()).then_some(shared_params),
                    variants: vec![CliFightVariant {
                        condition: weekly,
                        params: CliFightParams::stage_only(stage),
                    }],
                }
            }
            // One variant per optional stage, each with its own open-condition.
            (false, true) => {
                let stages: Vec<&str> = (&self.stage_plan).try_into()?;
                let mut variants = Vec::with_capacity(stages.len());
                for stage in stages {
                    let stage = self.resolve_stage(stage)?;
                    variants.push(CliFightVariant {
                        condition: Self::stage_condition(stage, summary),
                        params: CliFightParams::stage_only(stage),
                    });
                }
                CliFightTask {
                    task_type: TaskType::Fight,
                    name: self.name.clone(),
                    params: (!shared_params.is_empty()).then_some(shared_params),
                    variants,
                }
            }
            // Weekly schedule AND each stage's open-condition.
            (true, true) => {
                let stages: Vec<&str> = (&self.stage_plan).try_into()?;
                let weekly = Condition::from(self.weekly_schedule.as_ref().context(
                    "FightTask UseWeeklySchedule is true but WeeklySchedule is missing or invalid",
                )?);
                let mut variants = Vec::with_capacity(stages.len());
                for stage in stages {
                    let stage = self.resolve_stage(stage)?;
                    variants.push(CliFightVariant {
                        condition: Condition::And {
                            conditions: vec![weekly.clone(), Self::stage_condition(stage, summary)],
                        },
                        params: CliFightParams::stage_only(stage),
                    });
                }
                CliFightTask {
                    task_type: TaskType::Fight,
                    name: self.name.clone(),
                    params: (!shared_params.is_empty()).then_some(shared_params),
                    variants,
                }
            }
        };

        // MaaCore common switch: params.enable=false disables the self.
        if !self.is_enable {
            match &mut item.params {
                Some(params) => params.enable = Some(false),
                None => {
                    item.params = Some(CliFightParams {
                        enable: Some(false),
                        ..CliFightParams::default()
                    });
                }
            }
        }

        Ok(item)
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
    fn activity_schedule_condition_keeps_start_and_end() -> serde_json::Result<()> {
        use jiff::civil::date;

        let schedule = crate::activity::SideStorySchedule {
            start: date(2026, 1, 1).at(16, 0, 0, 0),
            end: date(2026, 1, 15).at(3, 59, 59, 0),
            timezone: 8,
        };
        let condition = WpfFightTask::activity_schedule_condition(schedule);
        let output = serde_json::to_value(&condition)?;

        assert_eq!(
            serde_json::from_value::<Condition>(output.clone())?,
            Condition::DateTime {
                start: Some(schedule.start),
                end: Some(schedule.end),
                timezone: TimeOffset::TimeZone(schedule.timezone),
            }
        );
        assert_eq!(
            output,
            serde_json::json!({
                "type": "DateTime",
                "start": "2026-01-01T16:00:00",
                "end": "2026-01-15T03:59:59",
                "timezone": 8,
            }),
        );
        Ok(())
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
            cli.tasks[0].get("params").and_then(|p| p.get("stage")),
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
            cli.tasks[0].get("params").and_then(|p| p.get("stage")),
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
            err.to_string()
                .contains("UseCustomAnnihilation is true but AnnihilationStage is empty"),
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
            serde_json::to_value(&cli.tasks[0]).unwrap(),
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
    fn optional_stages_use_weekday_and_always() {
        let config = fight_profile(serde_json::json!({
            "UseOptionalStage": true,
            "StagePlan": ["CE-6", "LS-6"],
        }));
        let (cli, summary) = migrate(config, None).unwrap();
        assert!(summary.is_empty());
        assert_eq!(
            serde_json::to_value(&cli.tasks[0]).unwrap(),
            serde_json::json!({
                "type": "Fight",
                "name": "剿灭",
                "variants": [
                    {
                        "condition": {
                            "type": "Weekday",
                            "weekdays": ["Tue", "Thu", "Sat", "Sun"],
                            "timezone": "Official",
                        },
                        "params": { "series": 0, "stage": "CE-6" },
                    },
                    {
                        "condition": { "type": "Always" },
                        "params": { "series": 0, "stage": "LS-6" },
                    },
                ]
            })
        );
    }

    #[test]
    fn weekly_schedule_single_stage() {
        let config = fight_profile(serde_json::json!({
            "UseWeeklySchedule": true,
            "WeeklySchedule": {
                "Sunday": false,
                "Monday": true,
                "Tuesday": false,
                "Wednesday": true,
                "Thursday": false,
                "Friday": true,
                "Saturday": false,
            },
            "StagePlan": "LS-6",
        }));
        let (cli, _) = migrate(config, None).unwrap();
        assert_eq!(
            serde_json::to_value(&cli.tasks[0]).unwrap(),
            serde_json::json!({
                "type": "Fight",
                "name": "剿灭",
                "variants": [{
                    "condition": {
                        "type": "Weekday",
                        "weekdays": ["Mon", "Wed", "Fri"],
                    },
                    "params": { "series": 0, "stage": "LS-6" },
                }]
            })
        );
    }

    #[test]
    fn weekly_and_optional_combined() {
        let config = fight_profile(serde_json::json!({
            "UseWeeklySchedule": true,
            "UseOptionalStage": true,
            "WeeklySchedule": {
                "Sunday": true,
                "Monday": false,
                "Tuesday": false,
                "Wednesday": false,
                "Thursday": false,
                "Friday": false,
                "Saturday": false,
            },
            "StagePlan": ["CE-6", "LS-6"],
            "Series": 2,
        }));
        let (cli, _) = migrate(config, None).unwrap();
        assert_eq!(
            serde_json::to_value(&cli.tasks[0]).unwrap(),
            serde_json::json!({
                "type": "Fight",
                "name": "剿灭",
                "params": { "series": 2 },
                "variants": [
                    {
                        "condition": {
                            "type": "And",
                            "conditions": [
                                { "type": "Weekday", "weekdays": ["Sun"] },
                                {
                                    "type": "Weekday",
                                    "weekdays": ["Tue", "Thu", "Sat", "Sun"],
                                    "timezone": "Official",
                                },
                            ],
                        },
                        "params": { "series": 0, "stage": "CE-6" },
                    },
                    {
                        "condition": {
                            "type": "And",
                            "conditions": [
                                { "type": "Weekday", "weekdays": ["Sun"] },
                                { "type": "Always" },
                            ],
                        },
                        "params": { "series": 0, "stage": "LS-6" },
                    },
                ]
            })
        );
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
            cli.tasks[0].pointer("/params/enable"),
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
        assert_eq!(cli.tasks[0]["params"]["stage"], "LS-6");
        assert!(summary.to_string().contains("missing WeeklySchedule"));
        Ok(())
    }
}
