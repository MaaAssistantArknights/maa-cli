//! The tasks to execute, for which account and when.
//!
//! ```yaml
//! version: 2
//! close_game: true
//! tasks:
//!   - type: Fight
//!     params: { series: 0 }
//!     inputs:
//!       stage: { id: stage, options: ["1-7", "CE-6"], default_index: 1 }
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

mod condition;
mod evaluate;

use std::collections::{BTreeMap, BTreeSet};

use condition::non_empty;
pub use condition::{Condition, TimeZone, current_remainder};
pub use evaluate::{
    AccountTasks, Answer, AnswerSource, BoxError, EvaluateArgs, EvaluateError, EvaluatedTask,
    SkipReason, TaskLocation, TaskOutcome, sessions,
};
use maa_task_params::TaskConfig;
use serde::{Deserialize, Deserializer, de::Error as _};
use serde_json::Value;

use crate::version::Version;

/// A task file of config v2.
///
/// Deserializing it checks all tasks and overrides, including those whose condition is not met.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    any(test, feature = "schema"),
    derive(schemars::JsonSchema),
    schemars(with = "RawTaskFile")
)]
#[cfg_attr(
    any(test, feature = "schema"),
    schemars(description = "A task file of maa-cli.")
)]
pub struct TaskFile {
    start_game: bool,
    close_game: bool,
    /// The tasks of the default account and of sessions without their own.
    tasks: Vec<TaskConfig<Condition>>,
    /// Empty if the file does not list any, so that the tasks are for the default account.
    sessions: Vec<Session>,
}

#[derive(Clone, Debug, PartialEq)]
struct Session {
    account: String,
    set: BTreeMap<String, String>,
    tasks: Option<Vec<TaskConfig<Condition>>>,
}

#[derive(Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[cfg_attr(any(test, feature = "schema"), schemars(transform = crate::schema::require_tasks))]
#[serde(deny_unknown_fields)]
struct RawTaskFile {
    #[serde(rename = "version")]
    #[cfg_attr(
        any(test, feature = "schema"),
        schemars(schema_with = "crate::schema::version")
    )]
    _version: Version,
    /// Whether to start the game before the tasks of each session.
    #[serde(default = "default_true")]
    start_game: bool,
    /// Whether to close the game after the last session.
    #[serde(default = "default_true")]
    close_game: bool,
    #[cfg_attr(any(test, feature = "schema"), schemars(length(min = 1)))]
    tasks: Option<Vec<TaskConfig<Condition>>>,
    /// The accounts to log in to one after another.
    #[cfg_attr(any(test, feature = "schema"), schemars(length(min = 1)))]
    sessions: Option<Vec<RawSession>>,
    /// The JSON Schema for editors, which maa-cli ignores.
    #[serde(rename = "$schema")]
    _schema: Option<String>,
}

#[derive(Deserialize)]
#[cfg_attr(
    any(test, feature = "schema"),
    derive(schemars::JsonSchema),
    schemars(rename = "Session")
)]
#[serde(deny_unknown_fields)]
struct RawSession {
    #[cfg_attr(any(test, feature = "schema"), schemars(length(min = 1)))]
    account: String,
    /// Answers to inputs by their `id`.
    #[serde(default, deserialize_with = "deserialize_answers")]
    #[cfg_attr(
        any(test, feature = "schema"),
        schemars(schema_with = "crate::schema::answers")
    )]
    set: BTreeMap<String, String>,
    /// Used instead of the `tasks` at the top level.
    #[cfg_attr(any(test, feature = "schema"), schemars(length(min = 1)))]
    tasks: Option<Vec<TaskConfig<Condition>>>,
}

impl<'de> Deserialize<'de> for TaskFile {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        let raw: RawTaskFile = serde_path_to_error::deserialize(de).map_err(D::Error::custom)?;
        Self::try_from(raw).map_err(D::Error::custom)
    }
}

fn default_true() -> bool {
    true
}

impl TaskFile {
    /// Returns whether to start the game before the tasks of each session.
    pub fn start_game(&self) -> bool {
        self.start_game
    }

    /// Returns whether to close the game after the last session.
    pub fn close_game(&self) -> bool {
        self.close_game
    }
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
        if tasks.is_none() && sessions.is_none() {
            return Err("either `tasks` or `sessions` is required".to_owned());
        }
        if sessions.is_some() && !start_game {
            return Err("`sessions` need `start_game: true` to switch accounts".to_owned());
        }
        let tasks = tasks.map(|list| non_empty("tasks", list)).transpose()?;
        let session = |raw: RawSession| {
            let RawSession {
                account,
                set,
                tasks: own,
            } = raw;
            if account.is_empty() {
                return Err("`account` cannot be empty".to_owned());
            }
            let own = own.map(|list| non_empty("tasks", list)).transpose()?;
            let Some(executed) = own.as_ref().or(tasks.as_ref()) else {
                return Err("`tasks` is required without a top-level `tasks`".to_owned());
            };
            let ids = input_ids(executed);
            if let Some(id) = set.keys().find(|id| !ids.contains(id.as_str())) {
                return Err(format!("no input has the id `{id}` written in `set`"));
            }
            Ok(Session {
                account,
                set,
                tasks: own,
            })
        };
        let sessions = sessions
            .map(|list| non_empty("sessions", list))
            .transpose()?
            .unwrap_or_default()
            .into_iter()
            .enumerate()
            .map(|(i, raw)| session(raw).map_err(|error| format!("`sessions[{i}]`: {error}")))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            start_game,
            close_game,
            sessions,
            tasks: tasks.unwrap_or_default(),
        })
    }
}

fn input_ids(tasks: &[TaskConfig<Condition>]) -> BTreeSet<&str> {
    let mut ids = BTreeSet::new();
    for task in tasks {
        task.collect_input_ids(&mut ids);
    }
    ids
}

fn deserialize_answers<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, String>, D::Error> {
    BTreeMap::<String, Value>::deserialize(deserializer)?
        .into_iter()
        .map(|(id, value)| match value {
            Value::String(answer) => Ok((id, answer)),
            Value::Bool(_) | Value::Number(_) => Ok((id, value.to_string())),
            Value::Null | Value::Array(_) | Value::Object(_) => Err(D::Error::custom(format!(
                "the answer to `{id}` must be a string, a number or a bool"
            ))),
        })
        .collect()
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[track_caller]
    fn assert_error(yaml: &str, expected: &str) {
        let error = yaml_serde::from_str::<TaskFile>(yaml).unwrap_err();
        let error = error.to_string();
        assert!(error.contains(expected), "{yaml}\n{error}");
    }

    #[test]
    fn formats_are_equivalent() {
        let yaml: TaskFile = yaml_serde::from_str(
            r#"
version: 2
start_game: true
close_game: false
tasks:
  - type: Fight
    name: daily
    if: { time_from: "16:00" }
    params: { series: 0 }
    inputs:
      stage: { id: stage, options: ["1-7", CE-6], default_index: 1 }
      medicine: { default: 1 }
    override_strategy: merge
    overrides:
      - if: { weekdays: [Tue], timezone: 8 }
        params: { medicine: 1 }
sessions:
  - account: "0123"
  - account: "5678"
    set: { stage: CE-6 }
    tasks: [{ type: Fight, inputs: { stage: { id: stage, default: x } } }]
"#,
        )
        .unwrap();
        let toml: TaskFile = toml::from_str(
            r#"
version = 2
start_game = true
close_game = false

[[tasks]]
type = "Fight"
name = "daily"
if = { time_from = "16:00" }
params.series = 0
inputs.medicine = { default = 1 }
inputs.stage = { id = "stage", options = ["1-7", "CE-6"], default_index = 1 }
override_strategy = "merge"

[[tasks.overrides]]
if = { weekdays = ["Tue"], timezone = 8 }
params = { medicine = 1 }

[[sessions]]
account = "0123"

[[sessions]]
account = "5678"
set = { stage = "CE-6" }
tasks = [{ type = "Fight", inputs = { stage = { id = "stage", default = "x" } } }]
"#,
        )
        .unwrap();
        assert_eq!(toml, yaml);
    }

    #[test]
    fn the_game_is_started_and_closed_by_default() {
        for (options, start_game, close_game) in [
            ("", true, true),
            ("start_game: false, ", false, true),
            ("close_game: false, ", true, false),
        ] {
            let yaml = format!("{{ version: 2, {options}tasks: [{{ type: Mall }}] }}");
            let file: TaskFile = yaml_serde::from_str(&yaml).unwrap();
            assert_eq!(
                (file.start_game(), file.close_game()),
                (start_game, close_game),
                "{yaml}"
            );
        }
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
                "{ version: 2, tasks: [{ type: Mall }], startup: true }",
                "unknown field `startup`",
            ),
            (
                "{ version: 2, tasks: [{ type: Mall }, { type: StartUp }] }",
                "tasks[1].type: unknown variant `StartUp`",
            ),
            (
                "{ version: 2, close_game: false, tasks: [{ type: CloseDown }] }",
                "tasks[0].type: unknown variant `CloseDown`",
            ),
            (
                "{ version: 2, start_game: false, tasks: [{ type: Mall }], \
                 sessions: [{ account: a }] }",
                "`sessions` need `start_game: true` to switch accounts",
            ),
        ] {
            assert_error(yaml, expected);
        }
    }

    #[test]
    fn invalid_sessions() {
        for (sessions, expected) in [
            ("[]", "`sessions` cannot be empty"),
            ("[{ tasks: [{ type: Mall }] }]", "missing field `account`"),
            (
                "[{ account: '', tasks: [{ type: Mall }] }]",
                "`sessions[0]`: `account` cannot be empty",
            ),
            (
                "[{ account: a, tasks: [{ type: Mall }] }, { account: b }]",
                "`sessions[1]`: `tasks` is required without a top-level `tasks`",
            ),
            (
                "[{ account: a, tasks: [{ type: startup }] }]",
                "sessions[0].tasks[0].type: unknown variant `startup`",
            ),
            (
                "[{ account: a, tasks: [{ type: Mall }, { type: Fight, inputs: { times: { default: [] } } }] }]",
                "sessions[0].tasks[1]: sessions[0].tasks: inputs.times:",
            ),
            (
                "[{ account: a, set: { x: 1 }, tasks: [{ type: Mall }] }]",
                "`sessions[0]`: no input has the id `x` written in `set`",
            ),
            (
                "[{ account: a, set: { x: [1] }, tasks: [{ type: Mall }] }]",
                "the answer to `x` must be a string, a number or a bool",
            ),
        ] {
            assert_error(&format!("{{ version: 2, sessions: {sessions} }}"), expected);
        }
    }

    #[test]
    fn invalid_tasks() {
        for (task, expected) in [
            ("{ name: x }", "missing field `type`"),
            ("{ type: fIgHt }", "unknown variant `fIgHt`"),
            (
                "{ params: { enable: false }, type: Fight, params: {} }",
                "duplicate field `params`",
            ),
            (
                "{ type: Fight, params: { drops: { 30012: 30 } } }",
                "expected a string",
            ),
            (
                "{ type: Fight, overrides: [] }",
                "tasks[0]: tasks: overrides: `overrides` cannot be empty",
            ),
            ("{ type: Fight, if: {} }", "a condition cannot be empty"),
            (
                "{ type: Fight, params: { DrGrandet: false }, inputs: { DrGrandet: { default: true } } }",
                "`DrGrandet`: a parameter cannot be in both `params` and `inputs`",
            ),
            (
                "{ type: Fight, overrides: [{ params: {} }] }",
                "missing field `if`",
            ),
            (
                "{ type: Fight, overrides: [{ if: { on_side_story: true } }] }",
                "tasks[0]: tasks: overrides[0]: missing field `params`",
            ),
            (
                "{ type: Fight, params: { stage: a }, overrides: \
                 [{ if: { on_side_story: true }, inputs: { stage: { id: stage } } }] }",
                "tasks[0]: tasks: overrides[0].inputs: unknown field `inputs`, expected `if` or `params`",
            ),
            (
                "{ type: Fight, overrides: [{ if: { weekdays: [Mon] }, params: {} }, \
                 { if: { weekdays: [Tue] }, params: { medicine: '1' } }] }",
                "tasks[0]: tasks: overrides[1].params.medicine: invalid type: string \"1\", expected i32",
            ),
        ] {
            assert_error(&format!("{{ version: 2, tasks: [{task}] }}"), expected);
        }
    }

    #[test]
    fn parameters_of_the_profile_are_rejected() {
        for (params, expected) in [
            ("params: { server: CN }", "unknown field `server`"),
            (
                "inputs: { penguin_id: { default: x } }",
                "unknown field `penguin_id`",
            ),
            (
                "overrides: [{ if: { weekdays: [Mon] }, params: { client_type: txwy } }]",
                "unknown field `client_type`",
            ),
        ] {
            assert_error(
                &format!("{{ version: 2, tasks: [{{ type: Fight, {params} }}] }}"),
                expected,
            );
        }
    }

    #[test]
    fn fight_parameters_need_the_right_type() {
        for (params, expected) in [
            (
                "params: { times: '1' }",
                "tasks[0]: tasks: params.times: invalid type: string \"1\", expected i32",
            ),
            (
                "params: { stone: 0.5 }",
                "tasks[0]: tasks: params.stone: invalid type: floating point `0.5`, expected i32",
            ),
            (
                "params: { drops: ['30012'] }",
                "tasks[0]: tasks: params.drops: invalid type: sequence, expected a map",
            ),
            (
                "inputs: { medicine: { default: '1' } }",
                "tasks[0]: tasks: inputs.medicine: invalid type: string \"1\", expected i32",
            ),
            (
                "overrides: [{ if: { weekdays: [Mon] }, params: { stage: 1 } }]",
                "tasks[0]: tasks: overrides[0].params.stage: invalid type: integer `1`, expected a string",
            ),
        ] {
            let yaml = |kind| format!("{{ version: 2, tasks: [{{ type: {kind}, {params} }}] }}");
            assert_error(&yaml("Fight"), expected);
            assert_error(&yaml("Mall"), "unknown field");
        }
    }
}
