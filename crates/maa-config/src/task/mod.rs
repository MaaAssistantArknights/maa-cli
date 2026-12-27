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
use log::warn;
use maa_task_params::{Input, ParamsLayer, ParamsTemplate};
use maa_types::TaskType;
use serde::{Deserialize, Deserializer, Serialize, de::Error as _};
use serde_json::{Map, Value};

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

#[derive(Clone, Debug, PartialEq)]
struct Task {
    kind: TaskType,
    name: Option<String>,
    condition: Option<Condition>,
    params: ParamsTemplate,
    /// Each of them can be applied to `params` on its own.
    overrides: Vec<Override>,
    override_strategy: OverrideStrategy,
}

#[derive(Clone, Debug, PartialEq)]
struct Override {
    condition: Condition,
    params: ParamsLayer,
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

// Serde buffers internally tagged variants, so each new deserializer needs its own path.
fn with_path<'de, D: Deserializer<'de>, T: Deserialize<'de>>(de: D) -> Result<T, D::Error> {
    serde_path_to_error::deserialize(de).map_err(|error| {
        // YAML may already report the path, or just the list containing the failing item.
        let path = error.path().to_string();
        let message = error.inner().to_string();
        match message.split_once(": ") {
            Some((prefix, _)) if prefix == path => error.into_inner(),
            Some((prefix, reason))
                if path
                    .rsplit_once('[')
                    .is_some_and(|(list, _)| list == prefix) =>
            {
                D::Error::custom(format_args!("{path}: {reason}"))
            }
            _ => D::Error::custom(error),
        }
    })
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
                maa_task_params::$module::InputChanges,
            >>),)*
        }

        impl TaskDefinition {
            fn into_task(self) -> Result<Task, String> {
                match self {
                    Self::StartUp => Err("StartUp is not supported, use `start_game` instead".to_owned()),
                    Self::CloseDown => Err("CloseDown is not supported, use `close_game` instead".to_owned()),
                    $(Self::$kind(task) => task.into_task(TaskType::$kind),)*
                }
            }
        }
    };
}

maa_task_params::for_each_task!(task_definitions);

#[derive(Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct TaskTemplate<P: Default, I: Default, C> {
    /// Only for display.
    name: Option<String>,
    /// The task is skipped unless this is met.
    #[serde(rename = "if")]
    condition: Option<Condition>,
    /// The parameters of MaaCore, see <https://docs.maa.plus/en-us/protocol/integration.html>.
    #[serde(default)]
    params: P,
    /// The parameters to ask for before the run.
    #[serde(default)]
    inputs: Ordered<I>,
    /// Changes to `params` and `inputs` under a condition.
    #[cfg_attr(any(test, feature = "schema"), schemars(length(min = 1)))]
    overrides: Option<Vec<RawOverride<P, C>>>,
    /// Which overrides to apply if the conditions of several are met.
    #[serde(default)]
    override_strategy: OverrideStrategy,
}

#[derive(Deserialize)]
#[cfg_attr(
    any(test, feature = "schema"),
    derive(schemars::JsonSchema),
    schemars(transform = crate::schema::require_changes)
)]
#[serde(deny_unknown_fields)]
struct RawOverride<P, C> {
    #[serde(rename = "if")]
    condition: Condition,
    params: Option<P>,
    /// The fields to change in inputs of the task, or new inputs.
    inputs: Option<Ordered<C>>,
}

// The order of questions is the order in the file, including unknown parameters.
#[derive(Default)]
#[cfg_attr(
    any(test, feature = "schema"),
    derive(schemars::JsonSchema),
    schemars(with = "T")
)]
struct Ordered<T> {
    fields: T,
    keys: Vec<String>,
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Ordered<T> {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        let map = Map::deserialize(de)?;
        let keys = map.keys().cloned().collect();
        let fields = with_path(Value::Object(map)).map_err(D::Error::custom)?;
        Ok(Self { fields, keys })
    }
}

fn to_map(fields: impl Serialize) -> Result<Map<String, Value>, String> {
    let Value::Object(map) = serde_json::to_value(fields).map_err(|err| err.to_string())? else {
        unreachable!("parameter structs serialize as objects")
    };
    Ok(map)
}

impl<T: Into<BTreeMap<String, Input>>> Ordered<T> {
    fn into_template(self, params: Map<String, Value>) -> Result<ParamsTemplate, String> {
        let mut fields = self.fields.into();
        let questions = self.keys.into_iter().map(|key| {
            let input = fields.remove(&key).expect("a question for every input key");
            (key, input)
        });
        ParamsTemplate::from_inputs(params, questions).map_err(|error| error.to_string())
    }
}

impl<T: Serialize> Ordered<T> {
    fn into_map(self) -> Result<Map<String, Value>, String> {
        let mut values = to_map(self.fields)?;
        Ok(self
            .keys
            .into_iter()
            .filter_map(|key| values.swap_remove(&key).map(|value| (key, value)))
            .collect())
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

/// Returns the ids of all inputs, including those in overrides.
fn input_ids(tasks: &[Task]) -> BTreeSet<&str> {
    let mut ids = BTreeSet::new();
    for task in tasks {
        ids.extend(task.params.inputs().filter_map(|(_, input)| input.id()));
        for item in &task.overrides {
            ids.extend(item.params.input_ids());
        }
    }
    ids
}

impl<P, I, C> TaskTemplate<P, I, C>
where
    P: Serialize + Default,
    I: Into<BTreeMap<String, Input>> + Default,
    C: Serialize + Default,
{
    fn into_task(self, kind: TaskType) -> Result<Task, String> {
        let params = self.inputs.into_template(to_map(self.params)?)?;
        let mut unknown = BTreeSet::new();
        let mut collect_unknown = |template: &ParamsTemplate| {
            let fixed = template.params().keys().map(String::as_str);
            let inputs = template.inputs().map(|(name, _)| name);
            for name in fixed.chain(inputs) {
                if !maa_task_params::known(kind).any(|(key, _)| name == key) {
                    unknown.insert(name.to_owned());
                }
            }
        };
        collect_unknown(&params);
        let check = |raw| {
            let item = Override::try_from(raw)?;
            let params = params
                .with_layer(&item.params)
                .map_err(|error| error.to_string())?;
            collect_unknown(&params);
            Ok(item)
        };
        let overrides = self
            .overrides
            .map(|list| convert("overrides", list, check))
            .transpose()?;
        for name in unknown {
            warn!("{kind} has no parameter `{name}`, passing it to MaaCore anyway");
        }

        Ok(Task {
            kind,
            name: self.name,
            condition: self.condition,
            params,
            overrides: overrides.unwrap_or_default(),
            override_strategy: self.override_strategy,
        })
    }
}

impl<P: Serialize + Default, C: Serialize + Default> TryFrom<RawOverride<P, C>> for Override {
    type Error = String;

    fn try_from(raw: RawOverride<P, C>) -> Result<Self, String> {
        if raw.params.is_none() && raw.inputs.is_none() {
            return Err("an override needs `params` or `inputs`".to_owned());
        }
        Ok(Self {
            condition: raw.condition,
            params: ParamsLayer::new(
                to_map(raw.params.unwrap_or_default())?,
                raw.inputs.unwrap_or_default().into_map()?,
            )
            .map_err(|err| err.to_string())?,
        })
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
        assert!(!error.contains("tasks[0]: tasks[0]:"), "{error}");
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
        inputs: { stage: { default_index: 2 } }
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
inputs.stage = { id = "stage", options = ["1-7", "CE-6"], default_index = 1 }
inputs.medicine = { default = 1 }
override_strategy = "merge"

[[tasks.overrides]]
if = { weekdays = ["Tue"], timezone = 8 }
params = { medicine = 1 }
inputs = { stage = { default_index = 2 } }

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
        let inputs = toml.tasks[0].params.inputs();
        assert!(inputs.map(|(name, _)| name).eq(["stage", "medicine"]));
    }

    #[test]
    fn overrides_keep_question_order_and_omitted_fields() {
        use maa_question::Resolver;

        let file: TaskFile = yaml_serde::from_str(
            r#"
version: 2
tasks:
  - type: Fight
    inputs:
      z: { default: 3 }
      times: { default: 1 }
      a: { default: false }
      stage: { id: stage, options: [CE-5, CE-6], default_index: 2, allow_custom: true }
    overrides:
      - if: { weekdays: [Tue] }
        inputs:
          extra: { default: 2.5 }
          stage: { allow_custom: false }
          medicine: { default: 0 }
"#,
        )
        .unwrap();
        let task = &file.tasks[0];
        let params = task.params.with_layer(&task.overrides[0].params).unwrap();
        assert!(
            params
                .inputs()
                .map(|(name, _)| name)
                .eq(["z", "times", "a", "stage", "extra", "medicine"])
        );
        let values = params.resolve(&mut Resolver::batch()).unwrap();
        assert_eq!(
            Value::Object(values),
            serde_json::json!({
                "z": 3, "times": 1, "a": false, "stage": "CE-6", "extra": 2.5, "medicine": 0
            })
        );
        let mut preset =
            Resolver::batch().with_presets([("stage".to_owned(), "1-7".to_owned())].into());
        assert!(matches!(
            params.resolve(&mut preset),
            Err(maa_question::Error::InvalidPreset { .. })
        ));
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
                "sessions[0].tasks[1]: inputs: future:",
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
                "`tasks[0]`: `overrides` cannot be empty",
            ),
            ("{ type: Fight, if: {} }", "a condition cannot be empty"),
            (
                "{ type: Fight, params: { stage: null } }",
                "tasks[0]: params.stage: invalid type",
            ),
            (
                "{ type: Fight, overrides: [{ params: {} }] }",
                "missing field `if`",
            ),
            (
                "{ type: Fight, overrides: [{ if: { on_side_story: true } }] }",
                "an override needs `params` or `inputs`",
            ),
            (
                "{ type: Fight, params: { stage: a }, overrides: \
                 [{ if: { on_side_story: true }, inputs: { stage: { id: stage } } }] }",
                "`tasks[0]`: `overrides[0]`: `stage`: missing field `type`",
            ),
            (
                "{ type: Fight, overrides: [{ if: { weekdays: [Mon] }, params: {} }, \
                 { if: { weekdays: [Tue] }, inputs: { medicine: { default: '1' } } }] }",
                "tasks[0]: overrides[1].inputs: medicine: invalid type: string \"1\", expected i64",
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
                "tasks[0]: params.times: invalid type: string \"1\", expected i64",
            ),
            (
                "params: { stone: 0.5 }",
                "tasks[0]: params.stone: invalid type: floating point `0.5`, expected i64",
            ),
            (
                "params: { drops: ['30012'] }",
                "tasks[0]: params.drops: invalid type: sequence, expected a map",
            ),
            (
                "inputs: { medicine: { default: '1' } }",
                "tasks[0]: inputs: medicine: unknown variant `string`, expected `int`",
            ),
            (
                "overrides: [{ if: { weekdays: [Mon] }, params: { stage: 1 } }]",
                "tasks[0]: overrides[0].params.stage: invalid type: integer `1`, expected a string",
            ),
        ] {
            let yaml = |kind| format!("{{ version: 2, tasks: [{{ type: {kind}, {params} }}] }}");
            assert_error(&yaml("Fight"), expected);
            assert!(yaml_serde::from_str::<TaskFile>(&yaml("Mall")).is_ok());
        }

        let raw: TaskDefinition = yaml_serde::from_str(
            "{ type: Fight, params: { enable: true, stage: '', series: -1, drops: { '1': 1 }, \
             medicines: 1 }, inputs: { times: { type: int }, DrGrandet: { default: false } } }",
        )
        .unwrap();
        let task = raw.into_task().unwrap();
        assert_eq!(
            maa_task_params::check(task.kind, &task.params),
            Ok(vec!["medicines".to_owned()])
        );
    }
}
