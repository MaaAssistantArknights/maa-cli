//! Task files: what to do for each account, and when.
//!
//! ```yaml
//! version: 2
//! close_game: true
//! tasks:
//!   - type: Fight
//!     params:
//!       stage: { input: { id: stage, options: ["1-7", "CE-6"], default_index: 1 } }
//!     overrides:
//!       - if: { on_side_story: true }
//!         params: { stage: "" }
//!   - type: Mall
//!     if: { time_from: "16:00" }
//! sessions:
//!   - account: "1234"
//!   - account: "5678"
//!     set: { stage: CE-6 }
//! ```
//!
//! [`TaskFile`] is deserialized from TOML, YAML or JSON, and [`TaskFile::evaluate`] turns it into
//! the sessions of a [`RunPlan`](maa_daemon::RunPlan).

mod condition;
mod evaluate;
pub(crate) mod params;

use std::collections::BTreeMap;

use condition::non_empty;
pub use condition::{Condition, TimeZone};
pub use evaluate::{
    AccountReport, Answer, AnswerSource, BoxError, EvaluateError, Evaluated, SkipReason,
    TaskLocation, TaskOutcome, TaskReport, Warning, mask,
};
use maa_task_params::ParamsTemplate;
use maa_types::TaskType;
use serde::{Deserialize, Deserializer, de::Error as _};
use serde_json::{Map, Value};

use crate::context::PROFILE_PARAMS;

/// A valid task file of version 2.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(try_from = "RawTaskFile")]
pub struct TaskFile {
    start_game: bool,
    close_game: bool,
    accounts: Accounts,
}

#[derive(Clone, Debug, PartialEq)]
enum Accounts {
    /// Whatever account the profile selects.
    Default(Vec<Task>),
    Sessions {
        /// The tasks of sessions without their own.
        shared: Vec<Task>,
        sessions: Vec<Session>,
    },
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct Session {
    /// The account to log in to, in quotes if it is a number
    #[serde(deserialize_with = "deserialize_account")]
    #[cfg_attr(test, schemars(regex(pattern = r"\S")))]
    account: String,
    /// Answers to the inputs of the tasks, by the `id` of the input
    #[serde(default, deserialize_with = "deserialize_answers")]
    #[cfg_attr(test, schemars(schema_with = "crate::schema::answers"))]
    set: BTreeMap<String, String>,
    /// Used instead of the `tasks` of the file
    #[serde(default, deserialize_with = "deserialize_tasks")]
    #[cfg_attr(test, schemars(length(min = 1)))]
    tasks: Option<Vec<Task>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[cfg_attr(test, schemars(transform = crate::schema::params_by_task_type))]
#[serde(deny_unknown_fields)]
struct Task {
    #[serde(rename = "type")]
    #[cfg_attr(test, schemars(schema_with = "crate::schema::task_type"))]
    task_type: TaskType,
    /// Only for display
    name: Option<String>,
    /// Skip the task unless this is met
    #[serde(rename = "if")]
    condition: Option<Condition>,
    #[serde(default, deserialize_with = "deserialize_params")]
    #[cfg_attr(test, schemars(schema_with = "crate::schema::params"))]
    params: ParamsTemplate,
    /// Parameters that replace those in `params` when a condition is met
    #[serde(default, deserialize_with = "deserialize_overrides")]
    #[cfg_attr(test, schemars(length(min = 1)))]
    overrides: Vec<Override>,
    #[serde(default)]
    override_strategy: OverrideStrategy,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct Override {
    #[serde(rename = "if")]
    condition: Condition,
    #[serde(deserialize_with = "deserialize_params")]
    #[cfg_attr(test, schemars(schema_with = "crate::schema::params"))]
    params: ParamsTemplate,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
enum OverrideStrategy {
    /// Apply the first override whose condition is met.
    #[default]
    First,
    /// Apply all overrides whose condition is met, in order.
    Merge,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[cfg_attr(
    test,
    schemars(
        title = "Task file of maa-cli",
        description = "Version 2",
        transform = crate::schema::require_tasks,
    )
)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawTaskFile {
    #[serde(rename = "version", deserialize_with = "deserialize_version")]
    #[cfg_attr(test, schemars(schema_with = "crate::schema::version"))]
    _version: (),
    /// Start the game and log in before the tasks
    #[serde(default = "default_start_game")]
    start_game: bool,
    /// Close the game after all tasks
    #[serde(default)]
    close_game: bool,
    /// Executed in order
    #[serde(default, deserialize_with = "deserialize_tasks")]
    #[cfg_attr(test, schemars(length(min = 1)))]
    tasks: Option<Vec<Task>>,
    /// Execute the tasks for each of these accounts
    #[serde(default, deserialize_with = "deserialize_sessions")]
    #[cfg_attr(test, schemars(length(min = 1)))]
    sessions: Option<Vec<Session>>,
    /// The JSON Schema for editors, ignored by maa-cli
    #[serde(rename = "$schema")]
    _schema: Option<String>,
}

fn default_start_game() -> bool {
    true
}

impl TryFrom<RawTaskFile> for TaskFile {
    type Error = String;

    fn try_from(raw: RawTaskFile) -> Result<Self, String> {
        let RawTaskFile {
            start_game,
            close_game,
            tasks,
            sessions,
            ..
        } = raw;

        let check_lifecycle = |list: &str, tasks: &[Task]| {
            for (i, task) in tasks.iter().enumerate() {
                let field = match task.task_type {
                    TaskType::StartUp if start_game => "start_game",
                    TaskType::CloseDown if close_game => "close_game",
                    _ => continue,
                };
                let task_type = task.task_type;
                return Err(format!(
                    "`{list}[{i}]`: set `{field}: false` to use your own {task_type} task"
                ));
            }
            Ok(())
        };
        if let Some(tasks) = &tasks {
            check_lifecycle("tasks", tasks)?;
        }
        for (i, session) in sessions.iter().flatten().enumerate() {
            match &session.tasks {
                Some(tasks) => check_lifecycle(&format!("sessions[{i}].tasks"), tasks)?,
                None if tasks.is_none() => {
                    return Err(format!(
                        "`sessions[{i}]`: `tasks` is required without a top-level `tasks`"
                    ));
                }
                None => {}
            }
        }

        let accounts = match (tasks, sessions) {
            (None, None) => return Err("either `tasks` or `sessions` is required".to_owned()),
            (Some(tasks), None) => Accounts::Default(tasks),
            (shared, Some(sessions)) => Accounts::Sessions {
                shared: shared.unwrap_or_default(),
                sessions,
            },
        };
        Ok(Self {
            start_game,
            close_game,
            accounts,
        })
    }
}

fn deserialize_version<'de, D: Deserializer<'de>>(deserializer: D) -> Result<(), D::Error> {
    match u32::deserialize(deserializer)? {
        2 => Ok(()),
        version => Err(D::Error::custom(format!(
            "unsupported version {version}, expected 2"
        ))),
    }
}

fn deserialize_tasks<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Vec<Task>>, D::Error> {
    deserialize_non_empty("tasks", deserializer).map(Some)
}

fn deserialize_sessions<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Vec<Session>>, D::Error> {
    deserialize_non_empty("sessions", deserializer).map(Some)
}

fn deserialize_overrides<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Override>, D::Error> {
    deserialize_non_empty("overrides", deserializer)
}

fn deserialize_non_empty<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    name: &str,
    deserializer: D,
) -> Result<Vec<T>, D::Error> {
    non_empty(name, Vec::deserialize(deserializer)?).map_err(D::Error::custom)
}

fn deserialize_account<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::String(account) if !account.trim().is_empty() => Ok(account),
        // The value itself is not shown because it is private.
        _ => Err(D::Error::custom(
            "`account` must be a non-empty string, use quotes if it is a number",
        )),
    }
}

fn deserialize_answers<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, String>, D::Error> {
    BTreeMap::<String, Value>::deserialize(deserializer)?
        .into_iter()
        .map(|(id, value)| {
            let answer = match value {
                Value::String(answer) => answer,
                Value::Bool(_) | Value::Number(_) => value.to_string(),
                Value::Null | Value::Array(_) | Value::Object(_) => {
                    return Err(D::Error::custom(format!(
                        "the answer to `{id}` must be a string, a number or a bool"
                    )));
                }
            };
            Ok((id, answer))
        })
        .collect()
}

fn deserialize_params<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<ParamsTemplate, D::Error> {
    let params = Map::deserialize(deserializer)?;
    if let Some(name) = PROFILE_PARAMS
        .iter()
        .find(|name| params.contains_key(**name))
    {
        let origin = match *name {
            "account_name" => "the account of the session or the profile",
            _ => "the profile",
        };
        return Err(D::Error::custom(format!(
            "`{name}` is set by {origin} and cannot be a parameter"
        )));
    }
    ParamsTemplate::try_from(params).map_err(D::Error::custom)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[track_caller]
    fn assert_error(yaml: &str, expected: &str) {
        let error = yaml_serde::from_str::<TaskFile>(yaml)
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "{yaml}\n{error}");
    }

    #[test]
    fn formats_are_equivalent() {
        let yaml: TaskFile = yaml_serde::from_str(
            r#"
version: 2
start_game: false
close_game: true
tasks:
  - type: StartUp
  - type: Fight
    name: daily
    if: { time_from: "16:00" }
    params:
      stage: { input: { id: stage, options: ["1-7", CE-6], default_index: 1 } }
    override_strategy: merge
    overrides:
      - if: { weekdays: [Tue], timezone: 8 }
        params: { medicine: 1 }
sessions:
  - account: "0123"
  - account: "5678"
    set: { stage: CE-6 }
    tasks: [{ type: StartUp }]
"#,
        )
        .unwrap();
        let toml: TaskFile = toml::from_str(
            r#"
version = 2
start_game = false
close_game = true

[[tasks]]
type = "StartUp"

[[tasks]]
type = "Fight"
name = "daily"
if = { time_from = "16:00" }
params.stage.input = { id = "stage", options = ["1-7", "CE-6"], default_index = 1 }
override_strategy = "merge"

[[tasks.overrides]]
if = { weekdays = ["Tue"], timezone = 8 }
params = { medicine = 1 }

[[sessions]]
account = "0123"

[[sessions]]
account = "5678"
set = { stage = "CE-6" }
tasks = [{ type = "StartUp" }]
"#,
        )
        .unwrap();
        let json: TaskFile = serde_json::from_str(
            r#"{
  "version": 2,
  "start_game": false,
  "close_game": true,
  "tasks": [
    { "type": "StartUp" },
    {
      "type": "Fight",
      "name": "daily",
      "if": { "time_from": "16:00" },
      "params": {
        "stage": { "input": { "id": "stage", "options": ["1-7", "CE-6"], "default_index": 1 } }
      },
      "override_strategy": "merge",
      "overrides": [{ "if": { "weekdays": ["Tue"], "timezone": 8 }, "params": { "medicine": 1 } }]
    }
  ],
  "sessions": [
    { "account": "0123" },
    { "account": "5678", "set": { "stage": "CE-6" }, "tasks": [{ "type": "StartUp" }] }
  ]
}"#,
        )
        .unwrap();
        assert_eq!(toml, yaml);
        assert_eq!(json, yaml);
    }

    #[test]
    fn only_startup_is_automatic_by_default() {
        let file: TaskFile =
            yaml_serde::from_str("{ version: 2, tasks: [{ type: Mall }] }").unwrap();
        assert!(file.start_game);
        assert!(!file.close_game);
    }

    #[test]
    fn invalid_files() {
        for (yaml, expected) in [
            ("{ tasks: [{ type: Mall }] }", "missing field `version`"),
            (
                "{ version: 1, tasks: [{ type: Mall }] }",
                "unsupported version 1, expected 2",
            ),
            ("{ version: 2 }", "either `tasks` or `sessions` is required"),
            ("{ version: 2, tasks: [] }", "`tasks` cannot be empty"),
            (
                "{ version: 2, tasks: [{ type: Mall }], sessions: [] }",
                "`sessions` cannot be empty",
            ),
            (
                "{ version: 2, tasks: [{ type: Mall }], startup: true }",
                "unknown field `startup`",
            ),
        ] {
            assert_error(yaml, expected);
        }
    }

    #[test]
    fn invalid_sessions() {
        for (sessions, expected) in [
            (
                "[{ account: a, tasks: [{ type: Mall }] }, { account: b }]",
                "`sessions[1]`: `tasks` is required without a top-level `tasks`",
            ),
            ("[{ account: a, tasks: [] }]", "`tasks` cannot be empty"),
            ("[{ tasks: [{ type: Mall }] }]", "missing field `account`"),
            (
                "[{ account: a, name: x, tasks: [{ type: Mall }] }]",
                "unknown field `name`",
            ),
            (
                "[{ account: a, set: { x: [1] }, tasks: [{ type: Mall }] }]",
                "the answer to `x` must be a string, a number or a bool",
            ),
            (
                "[{ account: a, set: { x: null }, tasks: [{ type: Mall }] }]",
                "the answer to `x` must be a string, a number or a bool",
            ),
        ] {
            assert_error(&format!("{{ version: 2, sessions: {sessions} }}"), expected);
        }
    }

    #[test]
    fn invalid_accounts_are_not_shown() {
        for account in ["1234567", "''", "' '", "null"] {
            let yaml = format!(
                "{{ version: 2, tasks: [{{ type: Mall }}], sessions: [{{ account: {account} }}] }}"
            );
            assert_error(&yaml, "use quotes if it is a number");
            let error = yaml_serde::from_str::<TaskFile>(&yaml).unwrap_err();
            assert!(!error.to_string().contains("1234567"));
        }
    }

    #[test]
    fn invalid_tasks() {
        for (task, expected) in [
            ("{ name: x }", "missing field `type`"),
            ("{ type: Fights }", "unknown variant `Fights`"),
            (
                "{ type: Fight, condition: {} }",
                "unknown field `condition`",
            ),
            ("{ type: Fight, if: {} }", "a condition cannot be empty"),
            (
                "{ type: Fight, overrides: [] }",
                "`overrides` cannot be empty",
            ),
            (
                "{ type: Fight, overrides: [{ params: {} }] }",
                "missing field `if`",
            ),
            (
                "{ type: Fight, overrides: [{ if: { on_side_story: true } }] }",
                "missing field `params`",
            ),
            (
                "{ type: Fight, override_strategy: last }",
                "unknown variant `last`, expected `first` or `merge`",
            ),
            (
                "{ type: Fight, params: { stage: { input: {} } } }",
                "`stage.input`: `type` is required",
            ),
        ] {
            assert_error(&format!("{{ version: 2, tasks: [{task}] }}"), expected);
        }
    }

    #[test]
    fn profile_parameters_are_rejected() {
        for name in PROFILE_PARAMS {
            let expected = format!("`{name}` is set by the");
            let params = format!("{{ {name}: x }}");
            assert_error(
                &format!("{{ version: 2, tasks: [{{ type: Fight, params: {params} }}] }}"),
                &expected,
            );
            assert_error(
                &format!(
                    "{{ version: 2, tasks: [{{ type: Fight, overrides: \
                     [{{ if: {{ weekdays: [Mon] }}, params: {params} }}] }}] }}"
                ),
                &expected,
            );
        }
    }

    #[test]
    fn automatic_and_own_startup_or_closedown_are_exclusive() {
        for (yaml, expected) in [
            (
                "{ version: 2, tasks: [{ type: Mall }, { type: StartUp }] }",
                "`tasks[1]`: set `start_game: false` to use your own StartUp task",
            ),
            (
                "{ version: 2, close_game: true, tasks: [{ type: CloseDown }] }",
                "`tasks[0]`: set `close_game: false` to use your own CloseDown task",
            ),
            (
                "{ version: 2, tasks: [{ type: Mall }], sessions: \
                 [{ account: a }, { account: b, tasks: [{ type: StartUp }] }] }",
                "`sessions[1].tasks[0]`: set `start_game: false`",
            ),
        ] {
            assert_error(yaml, expected);
        }
        for yaml in [
            "{ version: 2, start_game: false, close_game: true, tasks: [{ type: StartUp }] }",
            "{ version: 2, tasks: [{ type: CloseDown }] }",
        ] {
            assert!(yaml_serde::from_str::<TaskFile>(yaml).is_ok(), "{yaml}");
        }
    }
}
