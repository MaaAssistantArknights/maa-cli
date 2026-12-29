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

use std::collections::{BTreeMap, BTreeSet};

use condition::non_empty;
pub use condition::{Condition, TimeZone, current_remainder};
pub use evaluate::{
    AccountTasks, Answer, AnswerSource, BoxError, EvaluateArgs, EvaluateError, EvaluatedTask,
    SkipReason, TaskLocation, TaskOutcome, sessions,
};
use log::warn;
use maa_task_params::{InputFields, Template};
use serde::{Deserialize, Deserializer, Serialize, de::Error as _};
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
    tasks: Vec<Task>,
    /// Empty if the file does not list any, so that the tasks are for the default account.
    sessions: Vec<Session>,
}

#[derive(Clone, Debug, PartialEq)]
struct Session {
    account: String,
    set: BTreeMap<String, String>,
    tasks: Option<Vec<Task>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
enum OverrideStrategy {
    /// Apply the first override whose condition is met.
    #[default]
    First,
    /// Apply all overrides whose condition is met, in order.
    Merge,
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
    tasks: Option<Vec<TaskDefinition>>,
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
    tasks: Option<Vec<TaskDefinition>>,
}

// Serde buffers internally tagged variants and flattened fields. Track paths inside both.
fn with_path<'de, D: Deserializer<'de>, T: Deserialize<'de>>(de: D) -> Result<T, D::Error> {
    serde_path_to_error::deserialize(de).map_err(D::Error::custom)
}

impl<'de> Deserialize<'de> for TaskFile {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        let raw: RawTaskFile = with_path(de)?;
        Self::try_from(raw).map_err(D::Error::custom)
    }
}

macro_rules! task_definitions {
    (
        StartUp => start_up [$($start:literal),+],
        CloseDown => close_down [$($close:literal),+],
        $($kind:ident => $module:ident [$($alias:literal),+],)*
    ) => {
        #[derive(Deserialize)]
        #[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema), schemars(rename = "Task"))]
        #[serde(tag = "type")]
        enum TaskDefinition {
            #[serde($(alias = $start),+)]
            #[cfg_attr(any(test, feature = "schema"), schemars(skip))]
            StartUp,
            #[serde($(alias = $close),+)]
            #[cfg_attr(any(test, feature = "schema"), schemars(skip))]
            CloseDown,
            $(#[serde($(alias = $alias),+)]
            $kind(#[serde(deserialize_with = "with_path")] Box<TaskTemplate<
                maa_task_params::$module::Params,
                maa_task_params::$module::Inputs,
            >>),)*
        }

        #[derive(Clone, Debug, PartialEq)]
        enum Task {
            $($kind(Box<TaskTemplate<maa_task_params::$module::Params, maa_task_params::$module::Inputs>>),)*
        }

        macro_rules! with_task {
            ($value:expr, |$task:ident| $body:expr) => {
                match $value {
                    $(Task::$kind($task) => $body,)*
                }
            };
        }

        impl TaskDefinition {
            fn into_task(self) -> Result<Task, String> {
                match self {
                    Self::StartUp => Err("StartUp is not supported, use `start_game` instead".to_owned()),
                    Self::CloseDown => Err("CloseDown is not supported, use `close_game` instead".to_owned()),
                    $(Self::$kind(mut task) => {
                        if let Some(input) = &mut task.inputs.enable {
                            if task.params.enable.is_some() {
                                return Err("`enable`: a parameter cannot be in both `params` and `inputs`".into());
                            }
                            input.question.set_default_description("enable");
                        }
                        task.inputs.fields.prepare(&task.params.fields)?;
                        task.check_extensions(task.inputs.fields.extra.keys())?;
                        Ok(Task::$kind(task))
                    },)*
                }
            }
        }
    };
}

maa_task_params::for_each_task!(task_definitions);

mod evaluate;

/// Fixed values or questions in a task file, including the decision to run the task.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(bound(deserialize = "T: Deserialize<'de>, E: Deserialize<'de>"))]
pub struct TaskFields<T, E = bool> {
    /// Whether to run this task. Omit to keep the current setting.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(any(test, feature = "schema"), schemars(required))]
    pub enable: Option<E>,
    /// Task-specific parameters or questions.
    #[serde(flatten, deserialize_with = "with_path")]
    pub fields: T,
}

impl<T: Default, E> Default for TaskFields<T, E> {
    fn default() -> Self {
        Self {
            enable: None,
            fields: T::default(),
        }
    }
}

fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(de: D) -> Result<Option<T>, D::Error> {
    T::deserialize(de).map(Some)
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct TaskTemplate<P: Default, I: Default> {
    /// Only for display.
    name: Option<String>,
    /// The task is skipped unless this is met.
    #[serde(rename = "if")]
    condition: Option<Condition>,
    /// The parameters of MaaCore, see <https://docs.maa.plus/en-us/protocol/integration.html>.
    #[serde(default)]
    params: TaskFields<P>,
    /// The parameters to ask for before the run.
    #[serde(default)]
    inputs: TaskFields<I, InputFields<bool>>,
    /// Fixed values to apply before asking for inputs.
    #[cfg_attr(any(test, feature = "schema"), schemars(length(min = 1)))]
    #[serde(default, deserialize_with = "deserialize_overrides")]
    overrides: Vec<Override<P>>,
    /// Which overrides to apply if the conditions of several are met.
    #[serde(default)]
    override_strategy: OverrideStrategy,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct Override<P> {
    #[serde(rename = "if")]
    condition: Condition,
    params: TaskFields<P>,
}

fn deserialize_overrides<'de, D: Deserializer<'de>, P: Deserialize<'de>>(
    de: D,
) -> Result<Vec<Override<P>>, D::Error> {
    non_empty("overrides", Vec::deserialize(de)?).map_err(D::Error::custom)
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

// The items of the lists are converted here instead of by `serde(try_from)`, which does not tell
// the index of a wrong item.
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
        let tasks = tasks.map(|list| convert("tasks", list, TaskDefinition::into_task));
        let tasks = tasks.transpose()?;
        let session = |raw: RawSession| {
            let RawSession {
                account,
                set,
                tasks: own,
            } = raw;
            if account.is_empty() {
                return Err("`account` cannot be empty".to_owned());
            }
            let own = own.map(|list| convert("tasks", list, TaskDefinition::into_task));
            let own = own.transpose()?;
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
        let sessions = sessions.map(|list| convert("sessions", list, session));
        Ok(Self {
            start_game,
            close_game,
            sessions: sessions.transpose()?.unwrap_or_default(),
            tasks: tasks.unwrap_or_default(),
        })
    }
}

/// Converts all items of a list that cannot be empty.
fn convert<T, U>(
    name: &str,
    list: Vec<T>,
    mut item: impl FnMut(T) -> Result<U, String>,
) -> Result<Vec<U>, String> {
    let list = non_empty(name, list)?.into_iter().enumerate();
    list.map(|(i, raw)| item(raw).map_err(|error| format!("`{name}[{i}]`: {error}")))
        .collect()
}

fn input_ids(tasks: &[Task]) -> BTreeSet<&str> {
    let mut ids = BTreeSet::new();
    for task in tasks {
        with_task!(task, |task| {
            if let Some(input) = &task.inputs.enable {
                ids.extend(input.question.id());
            }
            ids.extend(task.inputs.fields.ids());
        });
    }
    ids
}

impl<P: Template + Default, I: Default> TaskTemplate<P, I> {
    fn check_extensions<'a>(
        &'a self,
        inputs: impl Iterator<Item = &'a String>,
    ) -> Result<(), String> {
        let fixed =
            std::iter::once(&self.params).chain(self.overrides.iter().map(|item| &item.params));
        let mut names = BTreeSet::from_iter(inputs);
        for params in fixed {
            for (name, value) in params.fields.extra() {
                if maa_task_params::PROFILE_PARAMS.contains(&name.as_str()) {
                    return Err(format!("`{name}` is set by the profile"));
                }
                if value.is_null() {
                    return Err(format!("`{name}`: null is not supported"));
                }
                names.insert(name);
            }
        }
        for name in names {
            warn!(
                "{} has no parameter `{name}`, passing it to MaaCore anyway",
                P::KIND
            );
        }
        Ok(())
    }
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
    tasks: [{ type: fight, inputs: { stage: { id: stage, default: x } } }]
"#,
        )
        .unwrap();
        let toml: TaskFile = toml::from_str(
            r#"
version = 2
start_game = true
close_game = false

[[tasks]]
type = "FIGHT"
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
                "`tasks[1]`: StartUp is not supported, use `start_game` instead",
            ),
            (
                "{ version: 2, close_game: false, tasks: [{ type: CloseDown }] }",
                "`tasks[0]`: CloseDown is not supported, use `close_game` instead",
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
                "[{ account: a, tasks: [{ type: StartUp }] }]",
                "`sessions[0]`: `tasks[0]`: StartUp is not supported",
            ),
            (
                "[{ account: a, tasks: [{ type: Mall }, { type: Fight, inputs: { future: { default: [] } } }] }]",
                "sessions[0].tasks[1]: sessions[0].tasks: inputs: future:",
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
                "{ type: Copilot, overrides: [{ if: { weekdays: [Mon] }, params: { future: null } }] }",
                "`future`: null is not supported",
            ),
            (
                "{ type: Fight, params: { DrGrandet: false }, inputs: { DrGrandet: { default: true } } }",
                "`DrGrandet`: a parameter cannot be in both `params` and `inputs`",
            ),
            (
                "{ type: Fight, params: { stage: null } }",
                "tasks[0]: tasks: params: stage: invalid type",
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
                "tasks[0]: tasks: overrides[1].params: medicine: invalid type: string \"1\", expected i32",
            ),
        ] {
            assert_error(&format!("{{ version: 2, tasks: [{task}] }}"), expected);
        }
    }

    #[test]
    fn parameters_of_the_profile_are_rejected() {
        for (params, expected) in [
            ("params: { server: CN }", "`server` is set by the profile"),
            (
                "inputs: { penguin_id: { default: x } }",
                "`penguin_id` is set by the profile",
            ),
            (
                "overrides: [{ if: { weekdays: [Mon] }, params: { client_type: txwy } }]",
                "`client_type` is set by the profile",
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
                "tasks[0]: tasks: params: times: invalid type: string \"1\", expected i32",
            ),
            (
                "params: { stone: 0.5 }",
                "tasks[0]: tasks: params: stone: invalid type: floating point `0.5`, expected i32",
            ),
            (
                "params: { drops: ['30012'] }",
                "tasks[0]: tasks: params: drops: invalid type: sequence, expected a map",
            ),
            (
                "inputs: { medicine: { default: '1' } }",
                "tasks[0]: tasks: inputs: medicine: unknown variant `string`, expected `int`",
            ),
            (
                "overrides: [{ if: { weekdays: [Mon] }, params: { stage: 1 } }]",
                "tasks[0]: tasks: overrides[0].params: stage: invalid type: integer `1`, expected a string",
            ),
        ] {
            let yaml = |kind| format!("{{ version: 2, tasks: [{{ type: {kind}, {params} }}] }}");
            assert_error(&yaml("Fight"), expected);
            assert!(yaml_serde::from_str::<TaskFile>(&yaml("Mall")).is_ok());
        }
    }
}
