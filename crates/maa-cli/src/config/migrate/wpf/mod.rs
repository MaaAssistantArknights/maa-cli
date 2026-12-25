use std::{collections::BTreeMap, io::BufReader, path::Path};

use anyhow::{Context, Result, bail, ensure};
use log::trace;
use maa_question::{Resolver, Select};
use maa_types::ClientType;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use super::{MigrationSummary, v1};
use crate::{config::Filetype, context::AppContext};

const SUPPORTED_CONFIG_VERSION: u32 = 1;

/// A task file of config v1, which is converted to config v2 before it is written.
#[derive(Debug, Serialize)]
pub(super) struct CliConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    client_type: Option<ClientType>,
    pub(super) tasks: Vec<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct WpfProfile {
    config_version: u32,
    #[serde(default)]
    current: Option<String>,
    configurations: BTreeMap<String, WpfConfig>,
    #[serde(flatten)]
    #[allow(dead_code)]
    unknown: Map<String, Value>,
}

#[derive(Debug, Deserialize)]
pub(super) struct WpfConfig {
    #[serde(rename = "TaskQueue", deserialize_with = "deserialize_task_queue")]
    task_queue: Vec<QueueEntry>,
    #[serde(default, rename = "Gui")]
    gui: WpfGuiSettings,
}

impl WpfConfig {
    fn migrate_tasks(
        &self,
        summary: &mut MigrationSummary,
        custom_schedule: Option<&Path>,
        schedule_base: Option<&Path>,
    ) -> Result<Option<CliConfig>> {
        let mut tasks = Vec::new();
        let mut schedule_applied = false;
        for entry in &self.task_queue {
            summary.warnings.extend(entry.warnings.iter().cloned());
            if let Some(item) = entry.task.migrate_task(
                &self.gui,
                summary,
                custom_schedule,
                &mut schedule_applied,
                schedule_base,
            )? {
                tasks.push(item);
            }
        }
        if custom_schedule.is_some() && !schedule_applied {
            bail!(
                "`--custom-schedule` was provided, but the WPF profile is not using custom infrastructure scheduling"
            );
        }
        Ok(Some(CliConfig {
            client_type: self.gui.client_type(),
            tasks,
        }))
    }
}

#[derive(Debug)]
enum WpfTask {
    StartUpTask(start_up::WpfStartUpTask),
    FightTask(fight::WpfFightTask),
    InfrastTask(infrast::WpfInfrastTask),
    RecruitTask(recruit::WpfRecruitTask),
    MallTask(mall::WpfMallTask),
    AwardTask(award::WpfAwardTask),
    RoguelikeTask(Box<roguelike::WpfRoguelikeTask>),
    ReclamationTask(reclamation::WpfReclamationTask),
    /// Unknown `$type` values are skipped during migration.
    Unsupported {
        type_tag: String,
        name: Option<String>,
    },
}

/// Migrates a MAA WPF GUI profile into a task file of config v2.
///
/// ```text
/// maa migrate wpf <input> [output]
/// ```
pub(crate) fn wpf(
    cx: &AppContext,
    file: &Path,
    out: Option<&Path>,
    profile_name: Option<String>,
    custom_schedule: Option<&Path>,
) -> Result<()> {
    ensure!(
        file.extension() == Some("json".as_ref()),
        "`maa migrate wpf` expected a MAA GUI profile (typically .json); input {file:?} is not a JSON file"
    );

    let profile_file = std::fs::File::open(file).context("Trying to open wpf profile")?;
    let profile: WpfProfile = serde_json::from_reader(BufReader::new(profile_file))?;
    ensure!(
        profile.config_version == SUPPORTED_CONFIG_VERSION,
        "Unsupported WPF ConfigVersion {} (expected {SUPPORTED_CONFIG_VERSION})",
        profile.config_version
    );
    let configuration = select_configuration(profile, profile_name, &mut cx.resolver())?;
    let (config, summary) = migrate_with_base(configuration, custom_schedule, file.parent())?;
    let mut notes = Vec::new();
    if config.client_type.is_none() {
        notes.push("the client in the GUI is unknown, `Official` is assumed".to_owned());
    }
    let value = v1::convert_task(serde_json::to_value(config)?, &mut notes)
        .context("Failed to convert the tasks to config v2")?;

    let mut temp_path = Default::default();
    let out = out.unwrap_or_else(|| {
        temp_path = file.with_extension("toml");
        temp_path.as_path()
    });
    let ft = Filetype::parse_filetype(out)
        .with_context(|| format!("Unsupported output format for {}", out.display()))?;
    if let Some(dir) = out.parent() {
        use maa_dirs::Ensure;
        dir.ensure()?;
    }
    maa_atomic_fs::create_new_with(out, |file| ft.write_to(file, &value))
        .with_context(|| format!("Failed to write migrated file {}", out.display()))?;

    eprint!("{summary}");
    v1::print_notes(&notes);
    eprintln!(
        "Experimental WPF migration: results may be inaccurate. Review the generated configuration before use."
    );
    Ok(())
}

/// Pick one configuration from a multi-profile GUI export.
///
/// When multiple configurations exist, `profile_name` can be
/// used to select one without an interactive prompt.
pub(super) fn select_configuration(
    mut profile: WpfProfile,
    profile_name: Option<String>,
    resolver: &mut Resolver<'_>,
) -> Result<WpfConfig> {
    let profile_name = match profile_name {
        Some(name) => name,
        None => match profile.configurations.len() {
            0 => bail!("GUI profile has no configuration"),
            1 => profile
                .configurations
                .keys()
                .next()
                .context("GUI profile has no configuration")?
                .clone(),
            _ => resolve_configuration_name(
                &profile.configurations,
                profile.current.as_deref(),
                resolver,
            )?,
        },
    };
    trace!("Selected configuration: {profile_name}");
    profile
        .configurations
        .remove(&profile_name)
        .with_context(|| format!("GUI configuration {profile_name} not found"))
}

fn resolve_configuration_name(
    configurations: &BTreeMap<String, WpfConfig>,
    current: Option<&str>,
    resolver: &mut Resolver<'_>,
) -> Result<String> {
    let default_index = configurations
        .keys()
        .position(|name| Some(name.as_str()) == current)
        .map_or(1, |i| i + 1);

    Select::<String>::new(configurations.keys().cloned())
        .and_then(|question| question.with_default_index(default_index))
        .context("Failed to build configuration selection")?
        .with_description("a GUI configuration")
        .resolve(resolver)
        .context("Failed to select GUI configuration")
}

/// Migrates a GUI configuration and checks that config v2 can express the result.
#[cfg(test)]
pub(super) fn migrate(
    config: WpfConfig,
    custom_schedule: Option<&Path>,
) -> Result<(CliConfig, MigrationSummary)> {
    let (config, summary) = migrate_with_base(config, custom_schedule, None)?;
    v1::convert_task(serde_json::to_value(&config)?, &mut Vec::new())?;
    Ok((config, summary))
}

pub(super) fn migrate_with_base(
    config: WpfConfig,
    custom_schedule: Option<&Path>,
    schedule_base: Option<&Path>,
) -> Result<(CliConfig, MigrationSummary)> {
    let mut summary = MigrationSummary::default();
    let value = config
        .migrate_tasks(&mut summary, custom_schedule, schedule_base)?
        .context("GUI configuration produced no CLI config")?;
    Ok((value, summary))
}

/// Meta / structural keys that are never reported as skipped fields.
const META_FIELDS: &[&str] = &["$type", "TaskType", "Name", "IsEnable"];

pub(super) fn report_unknown_fields(
    summary: &mut MigrationSummary,
    type_tag: &str,
    name: Option<String>,
    unknown: &serde_json::Map<String, Value>,
    handled: &[&str],
) {
    for (key, value) in unknown {
        if META_FIELDS.contains(&key.as_str()) || handled.contains(&key.as_str()) {
            continue;
        }
        if is_meaningful_json(value) {
            summary.skip_field(type_tag, name.clone(), key.clone());
        }
    }
}

fn is_meaningful_json(value: &Value) -> bool {
    match value {
        Value::Bool(v) => *v,
        Value::String(s) => !s.is_empty(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i != 0 && i != i64::from(i32::MAX)
            } else if let Some(f) = n.as_f64() {
                f != 0.0
            } else {
                true
            }
        }
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
        Value::Null => false,
    }
}

pub(super) fn split_semi_list(list: &str) -> Vec<String> {
    list.split(';')
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

fn deserialize_task_queue<'de, D>(deserializer: D) -> Result<Vec<QueueEntry>, D::Error>
where
    D: Deserializer<'de>,
{
    let items = Vec::<Value>::deserialize(deserializer)?;
    items
        .into_iter()
        .map(parse_wpf_task)
        .collect::<Result<Vec<_>, _>>()
        .map_err(serde::de::Error::custom)
}

#[derive(Debug)]
struct QueueEntry {
    task: WpfTask,
    warnings: Vec<String>,
}

fn parse_wpf_task(value: Value) -> Result<QueueEntry> {
    let type_tag = value
        .get("$type")
        .and_then(Value::as_str)
        .unwrap_or("<missing $type>");
    let name = value
        .get("Name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let mut warnings = Vec::new();
    let mut check = |fields: &[&str], nested: Option<(&str, &str)>| {
        let mut missing = fields
            .iter()
            .copied()
            .filter(|key| value.get(*key).is_none())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if let Some((list, key)) = nested
            && let Some(items) = value.get(list).and_then(Value::as_array)
        {
            for (index, item) in items.iter().enumerate() {
                if item.get(key).is_none() {
                    missing.push(format!("{list}[{index}].{key}"));
                }
            }
        }
        if !missing.is_empty() {
            let label = name.as_deref().map_or_else(
                || type_tag.to_owned(),
                |name| format!("{type_tag} `{name}`"),
            );
            warnings.push(format!(
                "{label}: missing {}, using defaults",
                missing.join(", ")
            ));
        }
    };
    let task = match type_tag {
        "StartUpTask" => {
            check(start_up::EXPECTED, None);
            WpfTask::StartUpTask(serde_json::from_value(value)?)
        }
        "FightTask" => {
            check(fight::EXPECTED, None);
            WpfTask::FightTask(fight::parse(value, &mut warnings)?)
        }
        "InfrastTask" => {
            check(infrast::EXPECTED, Some(("RoomList", "Room")));
            WpfTask::InfrastTask(serde_json::from_value(value)?)
        }
        "RecruitTask" => {
            check(recruit::EXPECTED, None);
            WpfTask::RecruitTask(serde_json::from_value(value)?)
        }
        "MallTask" => {
            check(mall::EXPECTED, None);
            WpfTask::MallTask(serde_json::from_value(value)?)
        }
        "AwardTask" => {
            check(award::EXPECTED, None);
            WpfTask::AwardTask(serde_json::from_value(value)?)
        }
        "RoguelikeTask" => {
            check(roguelike::EXPECTED, Some(("StartingOpers", "Name")));
            WpfTask::RoguelikeTask(Box::new(serde_json::from_value(value)?))
        }
        "ReclamationTask" => {
            check(reclamation::EXPECTED, None);
            WpfTask::ReclamationTask(serde_json::from_value(value)?)
        }
        other => WpfTask::Unsupported {
            type_tag: other.to_string(),
            name,
        },
    };
    Ok(QueueEntry { task, warnings })
}

impl WpfTask {
    fn migrate_task(
        &self,
        gui: &WpfGuiSettings,
        summary: &mut MigrationSummary,
        custom_schedule: Option<&Path>,
        schedule_applied: &mut bool,
        schedule_base: Option<&Path>,
    ) -> Result<Option<Value>> {
        match self {
            Self::StartUpTask(start_up) => {
                start_up.report_to(gui, summary);
                Ok(Some(serde_json::to_value(start_up.to_cli_task(gui))?))
            }
            Self::FightTask(fight) => {
                fight.report_to(summary);
                Ok(Some(serde_json::to_value(fight.to_cli_task(summary)?)?))
            }
            Self::InfrastTask(task) => {
                task.report_to(summary);
                Ok(Some(serde_json::to_value(task.to_cli_task(
                    summary,
                    custom_schedule,
                    schedule_applied,
                    schedule_base,
                )?)?))
            }
            Self::RecruitTask(task) => {
                task.report_to(summary);
                Ok(Some(Value::try_from(task)?))
            }
            Self::MallTask(task) => {
                task.report_to(summary);
                Ok(Some(Value::try_from(task)?))
            }
            Self::AwardTask(task) => {
                task.report_to(summary);
                Ok(Some(Value::try_from(task)?))
            }
            Self::RoguelikeTask(task) => {
                task.report_to(summary);
                Ok(Some(Value::try_from(task.as_ref())?))
            }
            Self::ReclamationTask(task) => {
                task.report_to(summary);
                Ok(Some(Value::try_from(task)?))
            }
            Self::Unsupported { type_tag, name } => {
                summary.skip_task(type_tag, name.clone());
                Ok(None)
            }
        }
    }
}

/// WPF GUI `Gui` object for the selected configuration.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct WpfGuiSettings {
    #[serde(default)]
    runtime_settings: Option<WpfRuntimeSettings>,
    #[serde(flatten)]
    #[allow(dead_code)]
    unknown: serde_json::Map<String, Value>,
}

impl WpfGuiSettings {
    /// Returns the client, or `None` if it is missing or unknown.
    fn client_type(&self) -> Option<ClientType> {
        let name = self.runtime_settings.as_ref()?.client_type.as_deref()?;
        match name {
            "" => None,
            "EN" => Some(ClientType::YoStarEN),
            "JP" => Some(ClientType::YoStarJP),
            "KR" => Some(ClientType::YoStarKR),
            name => name.parse().ok(),
        }
    }
}

/// `Gui.RuntimeSettings` fields used by migration.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WpfRuntimeSettings {
    #[serde(default)]
    client_type: Option<String>,
    #[serde(default)]
    start_game: Option<bool>,
    #[serde(flatten)]
    #[allow(dead_code)]
    unknown: serde_json::Map<String, Value>,
}

mod award;
mod fight;
mod infrast;
mod mall;
mod reclamation;
mod recruit;
mod roguelike;
mod start_up;

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn incomplete_tasks_keep_the_rest_of_the_queue() -> Result<()> {
        let config = serde_json::from_value(serde_json::json!({
            "TaskQueue": [
                {"$type":"StartUpTask"}, {"$type":"AwardTask"}, {"$type":"MallTask"},
                {"$type":"RecruitTask"}, {"$type":"ReclamationTask"}, {"$type":"RoguelikeTask","StartingOpers":[{}]},
                {"$type":"InfrastTask","RoomList":[{}]}, {"$type":"FightTask","UseOptionalStage":true},
                {"Name":"unidentified"},
                {"$type":"FightTask","StagePlan":"Annihilation","UseCustomAnnihilation":true}
            ]
        }))?;
        let (cli, summary) = migrate(config, None)?;
        assert_eq!(cli.tasks.len(), 9);
        assert_eq!(summary.skipped_tasks[0].type_tag, "<missing $type>");
        assert_eq!(cli.tasks[7]["params"]["enable"], false);
        assert_eq!(cli.tasks[8]["params"]["stage"], "Annihilation");
        let report = summary.to_string();
        for field in [
            "StagePlan",
            "AnnihilationStage",
            "Shopping",
            "RoomList[0].Room",
            "StartingOpers[0].Name",
            "MaxTimes",
            "Award",
            "AccountSwitchEnabled",
            "ToolToCraft",
            "Squad",
        ] {
            assert!(report.contains(field), "{report}");
        }
        Ok(())
    }

    #[test]
    fn unsupported_task_keeps_original_type_and_name() {
        let config = serde_json::json!({"TaskQueue": [
            {"$type": "UserDataUpdateTask", "Name": "sync", "IsEnable": false},
            {"$type": "AwardTask"},
        ]});
        let (_, summary) = migrate(serde_json::from_value(config).unwrap(), None).unwrap();
        assert_eq!(summary.skipped_tasks.len(), 1);
        assert_eq!(summary.skipped_tasks[0].type_tag, "UserDataUpdateTask");
        assert_eq!(summary.skipped_tasks[0].name.as_deref(), Some("sync"));
    }

    #[test]
    fn unsupported_config_version_is_rejected() {
        let file = tempfile::Builder::new().suffix(".json").tempfile().unwrap();
        std::fs::write(
            file.path(),
            serde_json::json!({
                "ConfigVersion": 2,
                "Current": "Default",
                "Configurations": {
                    "Default": {
                        "TaskQueue": [],
                        "Gui": {},
                    }
                }
            })
            .to_string(),
        )
        .unwrap();
        let cx = AppContext::for_test_at(Path::new("test"));
        let err = wpf(&cx, file.path(), None, None, None).unwrap_err();
        assert!(
            err.to_string().contains("Unsupported WPF ConfigVersion 2"),
            "{err}"
        );
    }

    #[test]
    fn split_semi_list_filters_empty_items() {
        assert_eq!(split_semi_list("加急许可;招聘许可;"), vec![
            "加急许可".to_string(),
            "招聘许可".to_string()
        ]);
        assert!(split_semi_list("").is_empty());
        assert!(split_semi_list(";;;").is_empty());
    }

    #[test]
    fn select_configuration_picks_named_or_sole_profile() {
        let sole: WpfProfile = serde_json::from_value(serde_json::json!({
            "ConfigVersion": 1,
            "Configurations": {
                "Only": {
                    "TaskQueue": [{
                        "$type": "AwardTask",
                        "Name": "",
                        "IsEnable": true,
                        "Award": true,
                        "Mail": false,
                        "FreeGacha": false,
                        "Orundum": false,
                        "Mining": false,
                        "SpecialAccess": false,
                    }],
                    "Gui": {},
                }
            }
        }))
        .unwrap();
        let mut input = std::io::empty();
        let mut output = std::io::sink();
        let mut resolver = Resolver::io(&mut input, &mut output);
        let cfg = select_configuration(sole, None, &mut resolver).unwrap();
        assert_eq!(cfg.task_queue.len(), 1);

        let multi: WpfProfile = serde_json::from_value(serde_json::json!({
            "ConfigVersion": 1,
            "Current": "Default",
            "Configurations": {
                "Default": { "TaskQueue": [], "Gui": {} },
                "Alt": { "TaskQueue": [], "Gui": {} },
            }
        }))
        .unwrap();
        select_configuration(multi, Some("Alt".into()), &mut resolver).unwrap();

        let missing: WpfProfile = serde_json::from_value(serde_json::json!({
            "ConfigVersion": 1,
            "Configurations": {
                "Default": { "TaskQueue": [], "Gui": {} },
            }
        }))
        .unwrap();
        let err = select_configuration(missing, Some("Nope".into()), &mut resolver).unwrap_err();
        assert!(err.to_string().contains("not found"), "{err}");

        let empty: WpfProfile = serde_json::from_value(serde_json::json!({
            "ConfigVersion": 1,
            "Configurations": {},
        }))
        .unwrap();
        let err = select_configuration(empty, None, &mut resolver).unwrap_err();
        assert!(err.to_string().contains("no configuration"), "{err}");
    }

    #[test]
    fn choose_profile_by_number_or_default() -> Result<()> {
        let configs = serde_json::from_value(serde_json::json!({
            "Alt": {"TaskQueue": []},
            "Default": {"TaskQueue": []},
        }))?;
        let current = Some("Default");
        let mut batch = Resolver::batch();
        assert_eq!(
            resolve_configuration_name(&configs, current, &mut batch)?,
            "Default"
        );
        for missing in [None, Some("Missing")] {
            assert_eq!(
                resolve_configuration_name(&configs, missing, &mut batch)?,
                "Alt"
            );
        }
        let mut input = "1\n\n".as_bytes();
        let mut output = Vec::new();
        let mut resolver = Resolver::io(&mut input, &mut output);
        assert_eq!(
            resolve_configuration_name(&configs, current, &mut resolver)?,
            "Alt"
        );
        assert_eq!(
            resolve_configuration_name(&configs, current, &mut resolver)?,
            "Default"
        );
        assert!(resolve_configuration_name(&configs, current, &mut resolver).is_err());
        Ok(())
    }

    #[test]
    fn report_unknown_fields_ignores_non_meaningful_values() {
        let mut summary = MigrationSummary::default();
        let unknown = serde_json::json!({
            "FutureFlag": true,
            "EmptyString": "",
            "Zero": 0,
            "MaxInt": 2147483647,
            "EmptyArray": [],
            "NullField": null,
        })
        .as_object()
        .unwrap()
        .clone();
        report_unknown_fields(&mut summary, "DemoTask", Some("x".into()), &unknown, &[]);
        assert_eq!(
            summary
                .skipped_fields
                .iter()
                .map(|f| f.field.as_str())
                .collect::<Vec<_>>(),
            ["FutureFlag"]
        );
    }
}
