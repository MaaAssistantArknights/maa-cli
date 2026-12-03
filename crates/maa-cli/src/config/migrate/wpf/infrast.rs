use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use jiff::civil::{Time, time};
use log::warn;
use maa_dirs::expand_tilde;
use maa_types::TaskType;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{MigrationSummary, report_unknown_fields};
use crate::config::task::{Condition, TimeOffset};

const HANDLED: &[&str] = &[
    "Mode",
    "RoomList",
    "UsesOfDrones",
    "DormThreshold",
    "OriginiumShardAutoReplenishment",
    "DormFilterNotStationed",
    "DormTrustEnabled",
    "ReceptionMessageBoard",
    "ReceptionClueExchange",
    "SendClue",
    "ContinueTraining",
    "CustomFileType",
    "Filename",
    "PlanSelect",
    "FiammettaTarget1",
    "FiammettaTarget2",
    "FiammettaTarget3",
    "FiammettaRecoveryEnabled",
    "UsePinusSylvestris",
    "UsePerceptionInformation",
    "UseWorldlyPlight",
    "UseAbyssalHunter",
];

const MINUTES_PER_DAY: u32 = 24 * 60;
const CUSTOM_MODE: i32 = 10000;

#[derive(Debug, Serialize)]
struct CliInfrastTask {
    #[serde(rename = "type")]
    task_type: TaskType,
    #[serde(skip_serializing_if = "str::is_empty")]
    name: String,
    params: CliInfrastParams,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    variants: Vec<CliInfrastVariant>,
}

#[derive(Debug, Serialize)]
struct CliInfrastVariant {
    condition: Condition,
    params: CliInfrastVariantParams,
}

#[derive(Debug, Serialize)]
struct CliInfrastVariantParams {
    plan_index: i32,
}

#[derive(Debug, Serialize)]
struct CliInfrastParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<i32>,
    facility: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    drones: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    threshold: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    replenish: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dorm_notstationed_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dorm_trust_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reception_message_board: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reception_clue_exchange: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reception_send_clue: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    continue_training: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    fiammetta_targets: Vec<String>,
    #[serde(skip_serializing_if = "is_false")]
    fiammetta_recovery_enabled: bool,
    #[serde(skip_serializing_if = "is_false")]
    use_pinus_sylvestris: bool,
    #[serde(skip_serializing_if = "is_false")]
    use_perception_information: bool,
    #[serde(skip_serializing_if = "is_false")]
    use_worldly_plight: bool,
    #[serde(skip_serializing_if = "is_false")]
    use_abyssal_hunter: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    filename: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan_index: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    enable: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WpfInfrastRoom {
    room: String,
    #[serde(default = "default_room_enabled")]
    is_enabled: bool,
}

/// WPF GUI `InfrastTask` (`$type = "InfrastTask"`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct WpfInfrastTask {
    name: String,
    is_enable: bool,
    mode: String,
    #[serde(default)]
    filename: String,
    #[serde(default = "default_plan_select")]
    plan_select: i32,
    #[serde(default)]
    continue_training: bool,
    room_list: Vec<WpfInfrastRoom>,
    uses_of_drones: String,
    dorm_threshold: i32,
    originium_shard_auto_replenishment: bool,
    dorm_filter_not_stationed: bool,
    dorm_trust_enabled: bool,
    reception_message_board: bool,
    reception_clue_exchange: bool,
    send_clue: bool,
    #[serde(default)]
    fiammetta_target1: String,
    #[serde(default)]
    fiammetta_target2: String,
    #[serde(default)]
    fiammetta_target3: String,
    #[serde(default)]
    fiammetta_recovery_enabled: bool,
    #[serde(default)]
    use_pinus_sylvestris: bool,
    #[serde(default)]
    use_perception_information: bool,
    #[serde(default)]
    use_worldly_plight: bool,
    #[serde(default)]
    use_abyssal_hunter: bool,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

fn default_plan_select() -> i32 {
    -1
}

fn default_room_enabled() -> bool {
    true
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Deserialize)]
struct CustomInfrastFile {
    plans: Vec<CustomInfrastPlan>,
}

#[derive(Debug, Deserialize)]
struct CustomInfrastPlan {
    #[serde(default)]
    period: Vec<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MergedSpan {
    /// `[start, end)` on a single day; `end == MINUTES_PER_DAY` means until midnight.
    NonWrap { start: u32, end: u32 },
    /// `[start, 24:00)` plus `[00:00, end)`.
    Wrap { start: u32, end: u32 },
}

impl WpfInfrastTask {
    fn mapped_mode(&self) -> Option<i32> {
        match self.mode.as_str() {
            "Normal" => Some(0),
            "Rotation" => Some(20000),
            _ => None,
        }
    }

    fn wants_custom(&self) -> bool {
        self.mode == "Custom" || (!self.filename.is_empty() && self.mode != "Rotation")
    }

    pub(super) fn report_to(&self, summary: &mut MigrationSummary) {
        if !self.is_enable {
            summary.disable_task("InfrastTask", Some(self.name.clone()));
        }
        if !self.wants_custom() && self.mapped_mode().is_none() {
            summary.skip_field("InfrastTask", Some(self.name.clone()), "Mode");
        }
        report_unknown_fields(
            summary,
            "InfrastTask",
            Some(self.name.clone()),
            &self.unknown,
            HANDLED,
        );
    }

    pub(super) fn to_cli_task(
        &self,
        summary: &mut MigrationSummary,
        custom_schedule: Option<&Path>,
        schedule_applied: &mut bool,
        schedule_base: Option<&Path>,
    ) -> Result<impl Serialize> {
        if let Some(path) = custom_schedule
            && self.wants_custom()
        {
            *schedule_applied = true;
            warn_infrast_schedule_path();
            return self.try_custom_task(&path.to_string_lossy(), None);
        }

        if self.wants_custom() && !self.filename.is_empty() {
            warn_infrast_schedule_path();
            return match self.try_custom_task(&self.filename, schedule_base) {
                Ok(task) => Ok(task),
                Err(err) => {
                    warn!(
                        "InfrastTask custom schedule could not be read ({err}); copying the original filename"
                    );
                    Ok(self.custom_task_with_original_filename())
                }
            };
        }

        if self.wants_custom() {
            match self.try_custom_task(&self.filename, schedule_base) {
                Ok(task) => return Ok(task),
                Err(err) => {
                    warn!(
                        "InfrastTask custom schedule skipped ({err}); writing default infrast mode"
                    );
                    summary.skip_field("InfrastTask", Some(self.name.clone()), "Mode");
                }
            }
        }
        Ok(self.default_task())
    }

    fn custom_task_with_original_filename(&self) -> CliInfrastTask {
        let plan_index = (self.plan_select >= 0).then_some(self.plan_select);
        CliInfrastTask {
            task_type: TaskType::Infrast,
            name: self.name.clone(),
            params: self.shared_params(Some(CUSTOM_MODE), Some(self.filename.clone()), plan_index),
            variants: Vec::new(),
        }
    }

    fn default_task(&self) -> CliInfrastTask {
        let mode = if self.wants_custom() {
            Some(0)
        } else {
            self.mapped_mode()
        };
        CliInfrastTask {
            task_type: TaskType::Infrast,
            name: self.name.clone(),
            params: self.shared_params(mode, None, None),
            variants: Vec::new(),
        }
    }

    fn shared_params(
        &self,
        mode: Option<i32>,
        filename: Option<String>,
        plan_index: Option<i32>,
    ) -> CliInfrastParams {
        let custom = mode == Some(CUSTOM_MODE);
        let default_shift = mode == Some(0);
        let fiammetta = default_shift && self.fiammetta_recovery_enabled;
        CliInfrastParams {
            mode,
            facility: self
                .room_list
                .iter()
                .filter(|room| room.is_enabled)
                .map(|room| room.room.clone())
                .collect(),
            drones: (!custom).then(|| self.uses_of_drones.clone()),
            // Prefer f64 so TOML/JSON emit `0.3` instead of the f32 binary expansion.
            threshold: Some(f64::from(self.dorm_threshold) / 100.0),
            replenish: Some(self.originium_shard_auto_replenishment),
            dorm_notstationed_enabled: Some(self.dorm_filter_not_stationed),
            dorm_trust_enabled: Some(self.dorm_trust_enabled),
            reception_message_board: Some(self.reception_message_board),
            reception_clue_exchange: Some(self.reception_clue_exchange),
            reception_send_clue: Some(self.send_clue),
            continue_training: Some(self.continue_training),
            fiammetta_targets: if fiammetta {
                self.fiammetta_targets()
            } else {
                Default::default()
            },
            fiammetta_recovery_enabled: fiammetta,
            use_pinus_sylvestris: default_shift && self.use_pinus_sylvestris,
            use_perception_information: default_shift && self.use_perception_information,
            use_worldly_plight: default_shift && self.use_worldly_plight,
            use_abyssal_hunter: default_shift && self.use_abyssal_hunter,
            filename,
            plan_index,
            enable: (!self.is_enable).then_some(false),
        }
    }

    fn fiammetta_targets(&self) -> Vec<String> {
        [
            &self.fiammetta_target1,
            &self.fiammetta_target2,
            &self.fiammetta_target3,
        ]
        .into_iter()
        .filter(|name| !name.is_empty())
        .cloned()
        .collect()
    }

    fn try_custom_task(
        &self,
        filename: &str,
        schedule_base: Option<&Path>,
    ) -> Result<CliInfrastTask> {
        ensure!(!filename.is_empty(), "custom mode has empty Filename");
        let written = filename.to_owned();
        let filename = resolve_infrast_filename(filename, schedule_base);
        let schedule = load_custom_schedule(&filename)?;
        let n_plans =
            i32::try_from(schedule.plans.len()).context("too many plans in custom infrast file")?;

        let time_rotation = self.plan_select < 0;
        let variants = if time_rotation {
            match variants_from_schedule(&schedule) {
                Ok(variants) => variants,
                Err(err) => {
                    warn!(
                        "InfrastTask custom schedule periods could not be converted ({err}); using plan_index"
                    );
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };

        let plan_index = if variants.is_empty() {
            warn!(
                "InfrastTask: custom schedule with {} plan(s); no period data, using plan_index",
                schedule.plans.len()
            );
            let in_range = self.plan_select >= 0 && self.plan_select < n_plans;
            Some(if in_range { self.plan_select } else { 0 })
        } else {
            let days = variants
                .iter()
                .filter_map(|v| match &v.condition {
                    Condition::And { conditions } | Condition::Or { conditions } => {
                        conditions.iter().find_map(|c| match c {
                            Condition::DayMod { divisor, .. } => Some(*divisor),
                            Condition::And { conditions } => {
                                conditions.iter().find_map(|inner| match inner {
                                    Condition::DayMod { divisor, .. } => Some(*divisor),
                                    _ => None,
                                })
                            }
                            _ => None,
                        })
                    }
                    Condition::DayMod { divisor, .. } => Some(*divisor),
                    _ => None,
                })
                .max()
                .unwrap_or(1);
            let times: Vec<&str> = schedule
                .plans
                .iter()
                .filter_map(|plan| plan.period.first())
                .filter_map(|pair| pair.first())
                .map(String::as_str)
                .collect();
            warn!(
                "InfrastTask: custom schedule ({days} day(s), {} shift(s)); suggested run times: {}",
                schedule.plans.len(),
                times.join(", ")
            );
            None
        };

        Ok(CliInfrastTask {
            task_type: TaskType::Infrast,
            name: self.name.clone(),
            params: self.shared_params(Some(CUSTOM_MODE), Some(written), plan_index),
            variants,
        })
    }
}

fn warn_infrast_schedule_path() {
    warn!("检测到基建任务启用换班配置文件，建议手动检查文件路径是否合法");
}

fn resolve_infrast_filename(path: &str, schedule_base: Option<&Path>) -> PathBuf {
    let expanded = expand_tilde(Path::new(path));
    if expanded.is_absolute() {
        return expanded.into_owned();
    }
    match schedule_base {
        Some(dir) => dir.join(expanded),
        None => expanded.into_owned(),
    }
}

fn load_custom_schedule(path: &Path) -> Result<CustomInfrastFile> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("failed to read custom infrast file `{}`", path.display()))?;
    let file: CustomInfrastFile = serde_json::from_str(&text)
        .with_context(|| format!("failed to parse custom infrast file `{}`", path.display()))?;
    ensure!(!file.plans.is_empty(), "custom infrast file has no plans");
    Ok(file)
}

fn variants_from_schedule(file: &CustomInfrastFile) -> Result<Vec<CliInfrastVariant>> {
    let has_period: Vec<bool> = file.plans.iter().map(|p| !p.period.is_empty()).collect();
    if has_period.iter().any(|has| !*has) {
        if has_period.iter().any(|has| *has) {
            bail!("some plans have period and some do not");
        }
        return Ok(Vec::new());
    }

    let spans: Vec<MergedSpan> = file
        .plans
        .iter()
        .map(|plan| merge_plan_periods(&plan.period))
        .collect::<Result<_>>()?;
    let remainders = assign_day_remainders(&spans);
    let days = remainders.iter().copied().max().unwrap_or(0) + 1;

    spans
        .iter()
        .zip(remainders)
        .enumerate()
        .map(|(index, (span, remainder))| {
            Ok(CliInfrastVariant {
                condition: span_condition(*span, days, remainder),
                params: CliInfrastVariantParams {
                    plan_index: i32::try_from(index)?,
                },
            })
        })
        .collect()
}

fn parse_clock(value: &str) -> Result<Time> {
    Time::strptime("%H:%M", value)
        .or_else(|_| Time::strptime("%H:%M:%S", value))
        .with_context(|| format!("invalid time `{value}` in custom infrast period"))
}

fn time_to_minutes(time: Time) -> u32 {
    time.hour() as u32 * 60 + time.minute() as u32
}

fn minutes_to_time(minutes: u32) -> Option<Time> {
    (minutes < MINUTES_PER_DAY).then(|| time((minutes / 60) as i8, (minutes % 60) as i8, 0, 0))
}

fn period_to_segments(start: Time, end: Time) -> Vec<(u32, u32)> {
    let start_m = time_to_minutes(start);
    let mut end_m = time_to_minutes(end);
    if end.hour() == 23 && end.minute() == 59 {
        end_m = MINUTES_PER_DAY;
    }
    if start_m == end_m {
        Vec::new()
    } else if start_m < end_m {
        vec![(start_m, end_m)]
    } else {
        vec![(start_m, MINUTES_PER_DAY), (0, end_m)]
    }
}

fn merge_plan_periods(period: &[Vec<String>]) -> Result<MergedSpan> {
    let mut segments = Vec::new();
    for entry in period {
        ensure!(
            entry.len() == 2,
            "period entry must be [start, end], got {entry:?}"
        );
        let start = parse_clock(&entry[0])?;
        let end = parse_clock(&entry[1])?;
        segments.extend(period_to_segments(start, end));
    }
    ensure!(!segments.is_empty(), "plan period is empty after parsing");
    segments.sort_by_key(|seg| seg.0);

    let mut merged: Vec<(u32, u32)> = Vec::new();
    for (start, end) in segments {
        if let Some(last) = merged.last_mut()
            && start <= last.1
        {
            last.1 = last.1.max(end);
        } else {
            merged.push((start, end));
        }
    }

    match merged.as_slice() {
        [(start, end)] => Ok(MergedSpan::NonWrap {
            start: *start,
            end: *end,
        }),
        [(0, morning_end), (night_start, night_end)] if *night_end == MINUTES_PER_DAY => {
            Ok(MergedSpan::Wrap {
                start: *night_start,
                end: *morning_end,
            })
        }
        other => bail!("unsupported disjoint period segments: {other:?}"),
    }
}

fn span_coverage(span: MergedSpan) -> [bool; MINUTES_PER_DAY as usize] {
    let mut bits = [false; MINUTES_PER_DAY as usize];
    match span {
        MergedSpan::NonWrap { start, end } => {
            for minute in start..end {
                bits[minute as usize] = true;
            }
        }
        MergedSpan::Wrap { start, end } => {
            for minute in start..MINUTES_PER_DAY {
                bits[minute as usize] = true;
            }
            for minute in 0..end {
                bits[minute as usize] = true;
            }
        }
    }
    bits
}

fn coverages_overlap(left: &[bool], right: &[bool]) -> bool {
    left.iter().zip(right).any(|(a, b)| *a && *b)
}

fn assign_day_remainders(spans: &[MergedSpan]) -> Vec<u32> {
    let coverages: Vec<[bool; MINUTES_PER_DAY as usize]> =
        spans.iter().copied().map(span_coverage).collect();
    let mut occupied: Vec<[bool; MINUTES_PER_DAY as usize]> = Vec::new();
    let mut remainders = Vec::with_capacity(spans.len());
    for coverage in &coverages {
        let remainder = occupied
            .iter()
            .position(|day| !coverages_overlap(day, coverage))
            .unwrap_or_else(|| {
                occupied.push([false; MINUTES_PER_DAY as usize]);
                occupied.len() - 1
            });
        for (dst, src) in occupied[remainder].iter_mut().zip(coverage) {
            *dst |= src;
        }
        remainders.push(remainder as u32);
    }
    remainders
}

fn day_mod(divisor: u32, remainder: u32) -> Condition {
    Condition::DayMod {
        divisor,
        remainder,
        timezone: TimeOffset::Local,
    }
}

fn time_range(start: Option<Time>, end: Option<Time>) -> Condition {
    Condition::Time {
        start,
        end,
        timezone: TimeOffset::Local,
    }
}

fn span_condition(span: MergedSpan, days: u32, remainder: u32) -> Condition {
    let time = match span {
        MergedSpan::NonWrap { start, end } => {
            time_range(minutes_to_time(start), minutes_to_time(end))
        }
        MergedSpan::Wrap { start, end } => time_range(minutes_to_time(start), minutes_to_time(end)),
    };

    if days <= 1 {
        return time;
    }

    match span {
        MergedSpan::NonWrap { .. } => Condition::And {
            conditions: vec![day_mod(days, remainder), time],
        },
        MergedSpan::Wrap { start, end } => Condition::Or {
            conditions: vec![
                Condition::And {
                    conditions: vec![
                        day_mod(days, remainder),
                        time_range(minutes_to_time(start), None),
                    ],
                },
                Condition::And {
                    conditions: vec![
                        day_mod(days, (remainder + 1) % days),
                        time_range(None, minutes_to_time(end)),
                    ],
                },
            ],
        },
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::sync::{Mutex, OnceLock};

    use super::{
        super::{WpfConfig, migrate, migrate_with_base},
        *,
    };
    use crate::config::migrate::MigrationSummary;

    static WARNS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
    static LOGGER: WarnCapture = WarnCapture;

    struct WarnCapture;

    impl log::Log for WarnCapture {
        fn enabled(&self, metadata: &log::Metadata) -> bool {
            metadata.level() <= log::Level::Warn
        }

        fn log(&self, record: &log::Record) {
            if self.enabled(record.metadata())
                && let Some(warns) = WARNS.get()
            {
                warns.lock().unwrap().push(record.args().to_string());
            }
        }

        fn flush(&self) {}
    }

    fn install_warn_capture() {
        WARNS.get_or_init(|| Mutex::new(Vec::new()));
        let _ = log::set_logger(&LOGGER);
        log::set_max_level(log::LevelFilter::Warn);
    }

    fn captured_warns() -> Vec<String> {
        WARNS.get().unwrap().lock().unwrap().clone()
    }

    fn sample_task(mode: &str, filename: &str, plan_select: i32) -> WpfInfrastTask {
        serde_json::from_value(serde_json::json!({
            "Name": "",
            "IsEnable": true,
            "Mode": mode,
            "Filename": filename,
            "PlanSelect": plan_select,
            "ContinueTraining": true,
            "RoomList": [{"Room": "Mfg"}, {"Room": "Trade"}],
            "UsesOfDrones": "Money",
            "DormThreshold": 30,
            "OriginiumShardAutoReplenishment": true,
            "DormFilterNotStationed": true,
            "DormTrustEnabled": true,
            "ReceptionMessageBoard": true,
            "ReceptionClueExchange": true,
            "SendClue": true,
        }))
        .unwrap()
    }

    fn write_schedule(contents: &str) -> tempfile::NamedTempFile {
        let file = tempfile::Builder::new().suffix(".json").tempfile().unwrap();
        std::fs::write(file.path(), contents).unwrap();
        file
    }

    fn to_json(task: &WpfInfrastTask, summary: &mut MigrationSummary) -> serde_json::Value {
        serde_json::to_value(task.to_cli_task(summary, None, &mut false, None).unwrap()).unwrap()
    }

    fn infrast_profile(mode: &str, filename: &str) -> WpfConfig {
        serde_json::from_value(serde_json::json!({
            "TaskQueue": [{
                "$type": "InfrastTask",
                "Name": "",
                "IsEnable": true,
                "Mode": mode,
                "Filename": filename,
                "PlanSelect": -1,
                "ContinueTraining": true,
                "RoomList": [{"Room": "Mfg"}, {"Room": "Trade"}],
                "UsesOfDrones": "Money",
                "DormThreshold": 30,
                "OriginiumShardAutoReplenishment": true,
                "DormFilterNotStationed": true,
                "DormTrustEnabled": true,
                "ReceptionMessageBoard": true,
                "ReceptionClueExchange": true,
                "SendClue": true,
            }],
            "Gui": {}
        }))
        .unwrap()
    }

    #[test]
    fn normal_mode_keeps_default_layout() {
        let task = sample_task("Normal", "", -1);
        let mut summary = MigrationSummary::default();
        let json = to_json(&task, &mut summary);
        assert!(summary.is_empty());
        assert_eq!(json["params"]["mode"], 0);
        assert!(json.get("variants").is_none() || json["variants"].as_array().unwrap().is_empty());
        assert!(json["params"].get("filename").is_none());
        assert_eq!(json["params"]["threshold"], 0.3);
    }

    #[test]
    fn facility_list_respects_room_switches() -> Result<()> {
        let mut task = sample_task("Normal", "", -1);
        task.room_list = serde_json::from_value(serde_json::json!([
            {"Room": "Trade", "IsEnabled": true},
            {"Room": "Recycle", "IsEnabled": false},
            {"Room": "Mfg"},
        ]))?;
        let mut summary = MigrationSummary::default();
        assert_eq!(
            to_json(&task, &mut summary)["params"]["facility"],
            serde_json::json!(["Trade", "Mfg"])
        );

        task.room_list.retain(|room| room.room == "Recycle");
        assert_eq!(
            to_json(&task, &mut summary)["params"]["facility"],
            serde_json::json!([])
        );
        Ok(())
    }

    #[test]
    fn missing_custom_file_copies_original_filename() {
        let task = sample_task("Custom", "/no/such/infrast-plan.json", -1);
        let mut summary = MigrationSummary::default();
        let json = to_json(&task, &mut summary);
        assert!(summary.is_empty());
        assert_eq!(json["params"]["mode"], CUSTOM_MODE);
        assert_eq!(json["params"]["filename"], "/no/such/infrast-plan.json");
        assert!(json["params"].get("plan_index").is_none());
        assert!(json.get("variants").is_none() || json["variants"].as_array().unwrap().is_empty());

        let fixed = sample_task("Custom", "/no/such/infrast-plan.json", 2);
        let json = to_json(&fixed, &mut summary);
        assert_eq!(json["params"]["plan_index"], 2);
        assert_eq!(json["params"]["filename"], "/no/such/infrast-plan.json");
    }

    #[test]
    fn warns_to_check_custom_schedule_path() {
        install_warn_capture();
        let mut summary = MigrationSummary::default();
        let before = captured_warns().len();
        let _ = to_json(&sample_task("Custom", "plan.json", -1), &mut summary);
        assert!(captured_warns()[before..].iter().any(|message| {
            message == "检测到基建任务启用换班配置文件，建议手动检查文件路径是否合法"
        }));
    }

    #[test]
    fn relative_filename_is_copied_as_written() {
        let dir = tempfile::tempdir().unwrap();
        let schedule_path = dir.path().join("plan.json");
        std::fs::write(
            &schedule_path,
            r#"{"plans":[{"period":[["09:00","21:00"]]}]}"#,
        )
        .unwrap();
        let (value, summary) = migrate_with_base(
            infrast_profile("Custom", "plan.json"),
            None,
            Some(dir.path()),
        )
        .unwrap();
        assert!(summary.is_empty());
        let json = serde_json::to_value(value).unwrap();
        assert_eq!(json["tasks"][0]["params"]["filename"], "plan.json");
        assert_eq!(json["tasks"][0]["params"]["mode"], CUSTOM_MODE);
        assert_eq!(json["tasks"][0]["variants"][0]["params"]["plan_index"], 0);
    }

    #[test]
    fn keeps_fiammetta_targets_for_default_mode() {
        let task = serde_json::from_value(serde_json::json!({
            "Name": "",
            "IsEnable": true,
            "Mode": "Normal",
            "Filename": "",
            "PlanSelect": -1,
            "ContinueTraining": false,
            "RoomList": [{"Room": "Dorm"}],
            "UsesOfDrones": "_NotUse",
            "DormThreshold": 30,
            "OriginiumShardAutoReplenishment": false,
            "DormFilterNotStationed": false,
            "DormTrustEnabled": false,
            "ReceptionMessageBoard": false,
            "ReceptionClueExchange": false,
            "SendClue": false,
            "FiammettaTarget1": "清流",
            "FiammettaTarget2": "可露希尔",
            "FiammettaTarget3": "但书",
            "FiammettaRecoveryEnabled": true,
        }))
        .unwrap();
        let mut summary = MigrationSummary::default();
        let json = to_json(&task, &mut summary);
        assert!(summary.is_empty());
        assert_eq!(
            json["params"]["fiammetta_targets"],
            serde_json::json!(["清流", "可露希尔", "但书"])
        );
        assert_eq!(json["params"]["fiammetta_recovery_enabled"], true);
        assert_eq!(json["params"]["mode"], 0);
    }

    #[test]
    fn omits_fiammetta_targets_outside_default_mode() {
        let file = write_schedule(r#"{"plans":[{"period":[["09:00","21:00"]]}]}"#);
        let task = serde_json::from_value(serde_json::json!({
            "Name": "",
            "IsEnable": true,
            "Mode": "Custom",
            "Filename": file.path(),
            "PlanSelect": -1,
            "ContinueTraining": true,
            "RoomList": [{"Room": "Dorm"}],
            "UsesOfDrones": "Money",
            "DormThreshold": 30,
            "OriginiumShardAutoReplenishment": false,
            "DormFilterNotStationed": false,
            "DormTrustEnabled": false,
            "ReceptionMessageBoard": false,
            "ReceptionClueExchange": false,
            "SendClue": false,
            "FiammettaTarget1": "清流",
            "FiammettaTarget2": "可露希尔",
            "FiammettaTarget3": "但书",
            "FiammettaRecoveryEnabled": true,
            "UsePinusSylvestris": true,
        }))
        .unwrap();
        let mut summary = MigrationSummary::default();
        let json = to_json(&task, &mut summary);
        assert!(summary.is_empty());
        assert_eq!(json["params"]["mode"], CUSTOM_MODE);
        assert!(json["params"].get("fiammetta_targets").is_none());
        assert!(json["params"].get("fiammetta_recovery_enabled").is_none());
        assert!(json["params"].get("use_pinus_sylvestris").is_none());
    }

    #[test]
    fn omits_fiammetta_targets_when_recovery_is_off() {
        let mut task = sample_task("Normal", "", -1);
        task.fiammetta_target1 = "清流".to_string();
        task.fiammetta_recovery_enabled = false;
        let mut summary = MigrationSummary::default();
        let json = to_json(&task, &mut summary);
        assert!(summary.is_empty());
        assert_eq!(json["params"]["mode"], 0);
        assert!(json["params"].get("fiammetta_targets").is_none());
        assert!(json["params"].get("fiammetta_recovery_enabled").is_none());
    }

    #[test]
    fn tilde_filename_is_copied_as_written() {
        let task = sample_task("Custom", "~/一图流-153-一天两换-MAA.json", -1);
        let mut summary = MigrationSummary::default();
        let json = to_json(&task, &mut summary);
        assert_eq!(json["params"]["filename"], "~/一图流-153-一天两换-MAA.json");
        assert_eq!(json["params"]["mode"], CUSTOM_MODE);
    }

    #[test]
    fn tilde_in_filename_expands_to_home() {
        let expanded = resolve_infrast_filename("~/一图流-153-一天两换-MAA.json", None);
        assert_eq!(
            expanded,
            expand_tilde(Path::new("~/一图流-153-一天两换-MAA.json")).into_owned()
        );
        assert!(expanded.is_absolute());
        assert!(!expanded.starts_with("~"));
    }

    #[test]
    fn one_day_two_shifts_generates_time_variants() {
        let schedule = r#"{
            "plans": [
                {"name": "A", "period": [["04:00", "16:00"]]},
                {"name": "B", "period": [["16:00", "23:59"], ["00:00", "04:00"]]}
            ]
        }"#;
        let file = write_schedule(schedule);
        let task = sample_task("Custom", file.path().to_str().unwrap(), -1);
        let mut summary = MigrationSummary::default();
        let json = to_json(&task, &mut summary);
        assert!(summary.is_empty());
        assert_eq!(json["params"]["mode"], CUSTOM_MODE);
        assert_eq!(json["params"]["filename"], file.path().to_str().unwrap());
        let variants = json["variants"].as_array().unwrap();
        assert_eq!(variants.len(), 2);
        assert_eq!(variants[0]["params"]["plan_index"], 0);
        assert_eq!(variants[0]["condition"]["type"], "Time");
        assert_eq!(variants[0]["condition"]["start"], "04:00:00");
        assert_eq!(variants[0]["condition"]["end"], "16:00:00");
        assert_eq!(variants[1]["params"]["plan_index"], 1);
        assert_eq!(variants[1]["condition"]["type"], "Time");
        assert_eq!(variants[1]["condition"]["start"], "16:00:00");
        assert_eq!(variants[1]["condition"]["end"], "04:00:00");
    }

    #[test]
    fn two_day_six_shifts_uses_day_mod() {
        let schedule = r#"{
            "plans": [
                {"period": [["04:00", "12:00"]]},
                {"period": [["12:00", "20:00"]]},
                {"period": [["20:00", "23:59"], ["00:00", "04:00"]]},
                {"period": [["04:00", "12:00"]]},
                {"period": [["12:00", "20:00"]]},
                {"period": [["20:00", "23:59"], ["00:00", "04:00"]]}
            ]
        }"#;
        let file = write_schedule(schedule);
        let task = sample_task("Custom", file.path().to_str().unwrap(), -1);
        let mut summary = MigrationSummary::default();
        let json = to_json(&task, &mut summary);
        let variants = json["variants"].as_array().unwrap();
        assert_eq!(variants.len(), 6);
        assert_eq!(variants[0]["condition"]["type"], "And");
        assert_eq!(variants[0]["condition"]["conditions"][0]["type"], "DayMod");
        assert_eq!(variants[0]["condition"]["conditions"][0]["divisor"], 2);
        assert!(
            variants[0]["condition"]["conditions"][0]
                .get("remainder")
                .is_none()
        );
        assert_eq!(variants[3]["condition"]["conditions"][0]["remainder"], 1);
        assert_eq!(variants[2]["condition"]["type"], "Or");
        assert_eq!(variants[5]["condition"]["type"], "Or");
        assert_eq!(variants[5]["params"]["plan_index"], 5);
    }

    #[test]
    fn optional_shift_uses_plan_index() {
        let schedule = r#"{"plans": [{"name": "A"}, {"name": "B"}]}"#;
        let file = write_schedule(schedule);
        let task = sample_task("Custom", file.path().to_str().unwrap(), 1);
        let mut summary = MigrationSummary::default();
        let json = to_json(&task, &mut summary);
        assert_eq!(json["params"]["mode"], CUSTOM_MODE);
        assert_eq!(json["params"]["plan_index"], 1);
        assert!(json.get("variants").is_none() || json["variants"].as_array().unwrap().is_empty());
    }

    #[test]
    fn custom_schedule_overrides_wpf_filename() {
        let schedule = r#"{
            "plans": [
                {"name": "A", "period": [["04:00", "16:00"]]},
                {"name": "B", "period": [["16:00", "23:59"], ["00:00", "04:00"]]}
            ]
        }"#;
        let file = write_schedule(schedule);
        let profile = infrast_profile("Custom", "/original/missing.json");
        let (value, summary) = migrate(profile, Some(file.path())).unwrap();
        assert!(summary.is_empty());
        let json = serde_json::to_value(value).unwrap();
        let task = &json["tasks"][0];
        assert_eq!(task["params"]["mode"], CUSTOM_MODE);
        assert_eq!(task["params"]["filename"], file.path().to_str().unwrap());
        assert_eq!(task["variants"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn custom_schedule_errors_when_profile_is_not_custom() {
        let profile = infrast_profile("Normal", "");
        let err = migrate(profile, Some(Path::new("plan.json"))).unwrap_err();
        assert!(err.to_string().contains("--custom-schedule"), "{err}");
    }

    #[test]
    fn custom_schedule_errors_when_override_file_missing() {
        let profile = infrast_profile("Custom", "/original/missing.json");
        let err = migrate(profile, Some(Path::new("/no/such/override.json"))).unwrap_err();
        assert!(
            err.to_string()
                .contains("failed to read custom infrast file"),
            "{err}"
        );
    }

    #[test]
    fn assign_days_packs_overlapping_clock_spans() {
        let spans = [
            MergedSpan::NonWrap {
                start: 4 * 60,
                end: 12 * 60,
            },
            MergedSpan::NonWrap {
                start: 12 * 60,
                end: 20 * 60,
            },
            MergedSpan::Wrap {
                start: 20 * 60,
                end: 4 * 60,
            },
            MergedSpan::NonWrap {
                start: 4 * 60,
                end: 12 * 60,
            },
            MergedSpan::NonWrap {
                start: 12 * 60,
                end: 20 * 60,
            },
            MergedSpan::Wrap {
                start: 20 * 60,
                end: 4 * 60,
            },
        ];
        assert_eq!(assign_day_remainders(&spans), vec![0, 0, 0, 1, 1, 1]);
    }
}
