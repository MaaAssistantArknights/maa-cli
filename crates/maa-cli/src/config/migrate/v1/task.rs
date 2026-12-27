use std::{collections::BTreeSet, iter::once};

use anyhow::{Context, Result, bail, ensure};
use maa_config::{PROFILE_PARAMS, task::TaskFile};
use maa_json_ext::{MapOps, insert, object};
use maa_task_params_v1::{
    map::StringMap, primitive::MAAPrimitive, value::MAAValueTemplate as Template,
};
use maa_types::{ClientType, TaskType};
use serde::Deserialize;
use serde_json::{Map, Value};

use super::condition::{self, combine};
use crate::legacy::task::{Condition, Strategy};

/// A task file of config v1 whose parameters are kept as written.
#[derive(Deserialize)]
struct FileV1 {
    client_type: Option<ClientType>,
    startup: Option<bool>,
    closedown: Option<bool>,
    tasks: Vec<TaskV1>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskV1 {
    name: Option<String>,
    #[serde(rename = "type")]
    kind: TaskType,
    #[serde(default)]
    params: ParamsV1,
    #[serde(default)]
    strategy: Strategy,
    #[serde(default)]
    variants: Vec<VariantV1>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VariantV1 {
    #[serde(default)]
    condition: Condition,
    #[serde(default)]
    params: ParamsV1,
}

type ParamsV1 = Map<String, Value>;

/// The tasks of an account, or all tasks if none of them logs in to an account.
struct Session {
    account: Option<String>,
    tasks: Vec<Task>,
}

/// A task of config v2.
struct Task {
    name: Option<String>,
    kind: TaskType,
    /// The account that a StartUp task logs in to.
    account: Option<String>,
    condition: Option<Value>,
    params: Params,
    overrides: Vec<(Value, Params)>,
    merges_overrides: bool,
}

type Params = StringMap<Param>;

/// A parameter of config v2.
#[derive(Clone, PartialEq)]
enum Param {
    /// The value in `params`.
    Fixed(Value),
    /// The question in `inputs`.
    Input(Value),
}

/// Converts a task file.
pub(in super::super) fn convert(value: Value, notes: &mut Vec<String>) -> Result<Value> {
    let file = FileV1::deserialize(value)?;
    let convert_tasks = |client, notes: &mut Vec<String>| {
        let tasks = file.tasks.iter().enumerate();
        let tasks = tasks.map(|(i, task)| {
            Task::convert(task, client, notes).with_context(|| format!("`tasks[{i}]`"))
        });
        tasks.collect::<Result<Vec<_>>>()
    };
    // The conditions depend on the client, which is only known after converting the parameters.
    let client = match file.client_type {
        Some(client) => client,
        None => client_type(&convert_tasks(ClientType::default(), &mut Vec::new())?)?,
    };
    notes.push(format!("`client_type` of the profile must be `{client}`"));
    let mut tasks = convert_tasks(client, notes)?;
    note_reports(&tasks, client, notes);
    for (i, task) in tasks.iter_mut().enumerate() {
        task.take_profile_params()
            .with_context(|| format!("`tasks[{i}]`"))?;
    }
    if !tasks.is_empty() {
        // Later, the indices in the errors would not match those of the original.
        let values = tasks.iter().map(|task| match task.kind {
            // These are replaced below.
            TaskType::StartUp | TaskType::CloseDown => object!("type" => "Award"),
            _ => task.to_value(),
        });
        TaskFile::deserialize(&object!(
            "version" => 2,
            "tasks" => values.collect::<Vec<_>>(),
        ))?;
    }

    apply_option(TaskType::StartUp, file.startup, &mut tasks)?;
    apply_option(TaskType::CloseDown, file.closedown, &mut tasks)?;
    ensure!(!tasks.is_empty(), "there are no tasks");
    tasks.retain(|task| !task.never_starts_or_closes());
    let mut sessions = split(tasks)?;
    let close_game = take_close_down(&mut sessions)?;
    let start_game = take_start_up(&mut sessions, notes)?;
    ensure!(
        sessions.iter().all(|session| !session.tasks.is_empty()),
        "there is nothing to do besides starting or closing the game. Use `maa startup` or `maa \
         closedown` instead"
    );
    if close_game {
        notes.push(
            if file.closedown == Some(false) {
                "Waydroid, if you use it, was not stopped after closing the game. Set \
                 `device.lifecycle` of the profile to `keep` if you want this"
            } else {
                "Waydroid, if you use it, was stopped after a run with a CloseDown task. Now it is \
                 only stopped if it was not running before. Run `maa device stop` afterwards \
                 to always stop it"
            }
            .to_owned(),
        );
    }

    let mut converted = object!(
        "version" => 2,
        "start_game" => start_game,
        "close_game" => close_game,
    );
    let lists: Vec<_> = sessions
        .iter()
        .map(|session| to_values(&session.tasks))
        .collect();
    let is_shared = lists.iter().all(|list| *list == lists[0]);
    if is_shared {
        insert!(converted, "tasks" => lists[0].clone());
    }
    if sessions[0].account.is_some() {
        ensure!(
            client.can_switch_account(),
            "client type `{client}` does not support switching accounts, remove `account_name`"
        );
        let sessions = sessions.into_iter().zip(lists).map(|(session, tasks)| {
            object!(
                "account" => @if_some session.account,
                "tasks" => @if_some (!is_shared).then_some(tasks),
            )
        });
        insert!(converted, "sessions" => sessions.collect::<Vec<_>>());
    }
    Ok(converted)
}

/// Returns the client that v1 uses for all tasks, which is the first one that an executed task
/// contains.
fn client_type(tasks: &[Task]) -> Result<ClientType> {
    let mut client = None;
    let mut is_certain = false;
    for (i, task) in tasks.iter().enumerate() {
        let context = || {
            format!(
                "`tasks[{i}]`: config v2 takes the client from the profile. Write one client, and \
                 create a profile for each client that you use"
            )
        };
        let Some(name) = task.fixed("client_type").with_context(context)? else {
            continue;
        };
        let named = ClientType::deserialize(name).with_context(|| format!("`tasks[{i}]`"))?;
        let first = *client.get_or_insert(named);
        ensure!(
            first == named,
            "`tasks[{i}]`: the client `{named}` differs from `{first}` of a task before. Use a \
             file for each client"
        );
        is_certain |= task.condition.is_none();
    }
    let client = client.unwrap_or_default();
    ensure!(
        is_certain || client == ClientType::Official,
        "the client is `{client}` only if the conditions of some tasks are met. Write \
         `client_type: {client}` at the top level of the file"
    );
    Ok(client)
}

/// Tells which reports the profile has to enable, and other effects on them.
fn note_reports(tasks: &[Task], client: ClientType, notes: &mut Vec<String>) {
    let kinds = [TaskType::Fight, TaskType::Recruit];
    let tasks: Vec<_> = tasks
        .iter()
        .filter(|task| kinds.contains(&task.kind))
        .collect();
    let server = client.server_report();
    let is_other = |param: &Param| match (param, server) {
        (Param::Fixed(value), Some(server)) => *value != server,
        _ => true,
    };
    if tasks
        .iter()
        .flat_map(|task| task.all("server"))
        .any(is_other)
    {
        notes.push(format!(
            "`server` is removed. It is always `{}` for `{client}`",
            server.unwrap_or("empty")
        ));
    }
    for (service, switch, id) in [
        ("penguin", "report_to_penguin", "penguin_id"),
        ("yituliu", "report_to_yituliu", "yituliu_id"),
    ] {
        let is_off = |param: &Param| *param == Param::Fixed(false.into());
        let is_on = |task: &&Task| {
            let value = task.fixed(switch);
            value.is_ok_and(|value| value == Some(&true.into()))
        };
        if tasks.iter().flat_map(|task| task.all(switch)).all(is_off) {
            continue;
        }
        let mut note = if server.is_none() {
            notes.push(format!(
                "`{switch}` is removed, because there are no reports for `{client}`"
            ));
            continue;
        } else if tasks.iter().all(is_on) {
            format!("`report.{service}` of the profile must be enabled")
        } else {
            format!(
                "`{switch}` was only enabled for some tasks, or depended on an answer or a \
                 condition. Now `report.{service}` of the profile decides for all Fight and \
                 Recruit tasks. Enable it if you want to report all of them"
            )
        };
        if tasks.iter().any(|task| task.all(id).next().is_some()) {
            note += &format!(". Copy `{id}` of the old file to its `id`");
        }
        notes.push(note);
    }
}

/// Applies `startup` or `closedown` of config v1 to the tasks of a type.
///
/// If it is omitted, the first task that starts or closes the game sets it. Once it is set, v1
/// enables the other tasks of the type, and adds one if there is none.
fn apply_option(kind: TaskType, mut option: Option<bool>, tasks: &mut Vec<Task>) -> Result<()> {
    let mut own = tasks.iter_mut().filter(|task| task.kind == kind).peekable();
    let is_missing = own.peek().is_none();
    let mut is_certain = false;
    let mut may_be_set = false;
    for task in own {
        if option == Some(true) {
            task.turn_on();
        } else if option.is_none() {
            let is_on = task.is_on();
            ensure!(
                !may_be_set || is_on == Some(true),
                "a {kind} task is enabled if one before it is, which is not known before the run"
            );
            if is_on == Some(true) && task.condition.is_none() {
                option = Some(true);
            }
            may_be_set |= is_on != Some(false);
        }
        is_certain |= task.condition.is_none();
    }
    if option != Some(true) || is_certain {
        return Ok(());
    }
    ensure!(
        is_missing,
        "a {kind} task is added whenever the conditions of the other ones are not met, which \
         config v2 cannot do. Remove `startup` or `closedown`, or the conditions"
    );
    let mut task = Task {
        name: None,
        kind,
        account: None,
        condition: None,
        params: Params::new(),
        overrides: Vec::new(),
        merges_overrides: false,
    };
    if kind == TaskType::StartUp {
        task.turn_on();
        tasks.insert(0, task);
    } else {
        tasks.push(task);
    }
    Ok(())
}

/// Splits the tasks before each login.
fn split(tasks: Vec<Task>) -> Result<Vec<Session>> {
    if tasks.iter().all(|task| task.account.is_none()) {
        let account = None;
        return Ok(vec![Session { account, tasks }]);
    }
    let mut sessions: Vec<Session> = Vec::new();
    for mut task in tasks {
        if task.kind == TaskType::StartUp {
            let account = task.account.take();
            let is_enabled = task
                .fixed("enable")
                .is_ok_and(|enable| enable.is_none_or(|enable| *enable == true));
            ensure!(
                account.is_some() && task.condition.is_none() && is_enabled,
                "if a StartUp task has an `account_name`, each of them needs one, and has to be \
                 executed regardless of conditions and answers"
            );
            let tasks = Vec::new();
            sessions.push(Session { account, tasks });
        }
        let session = sessions.last_mut();
        let session =
            session.context("the tasks before the first `account_name` have no account")?;
        session.tasks.push(task);
    }
    Ok(sessions)
}

/// Removes the StartUp tasks and returns the value of `start_game` that replaces them.
fn take_start_up(sessions: &mut [Session], notes: &mut Vec<String>) -> Result<bool> {
    let is_plain = |task: &Task| task.is_plain(TaskType::StartUp);
    let start_game = sessions
        .iter()
        .all(|session| session.tasks.first().is_some_and(is_plain));
    let mut always_started = true;
    if start_game {
        for session in &mut *sessions {
            always_started &= session.tasks.remove(0).is_on() == Some(true);
        }
    }
    ensure!(
        !contains(sessions, TaskType::StartUp),
        "config v2 has no StartUp task. `start_game` starts the game and logs in before all other \
         tasks. Move the StartUp task to the beginning, without conditions and questions"
    );
    if !always_started {
        notes.push(
            "`start_game_enabled` of a StartUp task was not `true`, or depended on an answer. Now \
             the game is always started if it is not running"
                .to_owned(),
        );
    }
    Ok(start_game)
}

/// Removes the CloseDown tasks and returns the value of `close_game` that replaces them.
///
/// Closing the game before switching to the next account is not necessary.
fn take_close_down(sessions: &mut [Session]) -> Result<bool> {
    let is_plain = |task: &mut Task| task.is_plain(TaskType::CloseDown);
    let mut close_game = false;
    for session in &mut *sessions {
        close_game = session.tasks.pop_if(is_plain).is_some();
    }
    ensure!(
        !contains(sessions, TaskType::CloseDown),
        "config v2 has no CloseDown task. `close_game` closes the game after all other tasks. Move \
         the CloseDown task to the end, without conditions and questions"
    );
    Ok(close_game)
}

fn contains(sessions: &[Session], kind: TaskType) -> bool {
    let mut tasks = sessions.iter().flat_map(|session| &session.tasks);
    tasks.any(|task| task.kind == kind)
}

fn to_values(tasks: &[Task]) -> Vec<Value> {
    tasks.iter().map(Task::to_value).collect()
}

impl Task {
    fn convert(task: &TaskV1, client: ClientType, notes: &mut Vec<String>) -> Result<Self> {
        let is_first = matches!(task.strategy, Strategy::First);
        let mut variants = Vec::new();
        for (i, variant) in task.variants.iter().enumerate() {
            let condition = condition::convert(&variant.condition, client, notes)
                .with_context(|| format!("`variants[{i}]`"))?;
            let is_always_met = condition.is_none();
            variants.push((condition, &variant.params));
            if is_first && is_always_met {
                // v1 does not get to the variants after it.
                break;
            }
        }
        // v1 skips the task if no variant is active.
        let conditions = variants.iter().map(|(condition, _)| condition.clone());
        let conditions = conditions.collect::<Option<Vec<_>>>();
        let condition = conditions
            .filter(|conditions| !conditions.is_empty())
            .map(|conditions| combine("any", conditions));

        let (params, overrides) = match &*variants {
            [] => (convert_params(&[&task.params], 0)?, Vec::new()),
            // It is active whenever the task is executed.
            [(_, params)] => {
                let mut merged = task.params.clone();
                merge(&mut merged, params)?;
                (convert_params(&[&merged], 0)?, Vec::new())
            }
            _ if is_first => convert_first(&task.params, &variants)?,
            _ => convert_merge(&task.params, variants)?,
        };
        let mut task = Self {
            name: task.name.clone(),
            kind: task.kind,
            account: None,
            condition,
            params,
            overrides,
            merges_overrides: !is_first,
        };
        task.trim_overrides();
        Ok(task)
    }

    /// Removes overrides that have no effect.
    fn trim_overrides(&mut self) {
        if self.merges_overrides {
            self.overrides.retain(|(_, params)| !params.is_empty());
        }
        // Before others, an empty one still prevents them from being applied.
        while let Some((_, params)) = self.overrides.last()
            && params.is_empty()
        {
            self.overrides.pop();
        }
    }

    /// Returns all values and questions for a parameter.
    fn all(&self, name: &str) -> impl Iterator<Item = &Param> {
        let overrides = self.overrides.iter().map(|(_, params)| params);
        once(&self.params)
            .chain(overrides)
            .filter_map(move |params| params.get(name))
    }

    /// Returns the value of a parameter, or an error if it depends on an answer or a condition.
    fn fixed(&self, name: &str) -> Result<Option<&Value>> {
        match self.all(name).collect::<Vec<_>>()[..] {
            [] => Ok(None),
            [Param::Fixed(value)] if self.params.contains_key(name) => Ok(Some(value)),
            _ => bail!("`{name}` depends on an answer or a condition"),
        }
    }

    fn remove(&mut self, name: &str) {
        self.params.shift_remove(name);
        for (_, params) in &mut self.overrides {
            params.shift_remove(name);
        }
        self.trim_overrides();
    }

    /// Removes the parameters that come from the profile, and remembers the account that a StartUp
    /// task logs in to.
    fn take_profile_params(&mut self) -> Result<()> {
        if self.kind == TaskType::StartUp {
            let account = self.fixed("account_name").context(
                "config v2 has a fixed list of accounts. Use a StartUp task for each account, or a \
                 file for each account",
            )?;
            self.account = match account {
                Some(Value::String(account)) if account.is_empty() => None,
                Some(Value::String(account)) => Some(account.clone()),
                Some(_) => bail!("`account_name` must be a string"),
                None => None,
            };
        }
        for name in PROFILE_PARAMS {
            self.remove(name);
        }
        self.remove("account_name");
        Ok(())
    }

    /// Returns the parameters that decide whether the task starts or closes the game, and their
    /// defaults.
    fn switches(&self) -> &'static [(&'static str, bool)] {
        match self.kind {
            TaskType::StartUp => &[("enable", true), ("start_game_enabled", false)],
            _ => &[("enable", true)],
        }
    }

    /// Returns whether the task starts or closes the game when it is executed, or `None` if this
    /// depends on an answer or a condition.
    fn is_on(&self) -> Option<bool> {
        let mut is_on = Some(true);
        for &(name, default) in self.switches() {
            match self.fixed(name) {
                Ok(value) if value.map_or(default, |value| *value == true) => {}
                Ok(_) => return Some(false),
                Err(_) => is_on = None,
            }
        }
        is_on
    }

    /// Makes the task always start or close the game when it is executed.
    fn turn_on(&mut self) {
        for (name, default) in self.switches() {
            self.remove(name);
            if !default {
                let on = Param::Fixed(true.into());
                self.params.insert((*name).to_owned(), on);
            }
        }
    }

    /// Returns whether this is a disabled StartUp or CloseDown task.
    fn never_starts_or_closes(&self) -> bool {
        matches!(self.kind, TaskType::StartUp | TaskType::CloseDown)
            && self
                .fixed("enable")
                .is_ok_and(|enable| enable == Some(&false.into()))
    }

    /// Returns whether the task does nothing else than starting or closing the game, regardless of
    /// conditions and answers.
    fn is_plain(&self, kind: TaskType) -> bool {
        let is_switch = |name: &String| self.switches().iter().any(|(switch, _)| switch == name);
        self.kind == kind
            && self.condition.is_none()
            && self.overrides.is_empty()
            && self.fixed("enable").is_ok()
            && self.params.keys().all(is_switch)
    }

    fn to_value(&self) -> Value {
        let mut task = object!(
            "type" => self.kind.to_str(),
            "name" => @if_some self.name.clone(),
            "if" => @if_some self.condition.clone(),
        );
        write_params(&self.params, &mut task);
        if self.overrides.is_empty() {
            return task;
        }
        if self.merges_overrides && self.overrides.len() > 1 {
            insert!(task, "override_strategy" => "merge");
        }
        let overrides = self.overrides.iter().map(|(condition, params)| {
            let mut item = object!("if" => condition.clone());
            write_params(params, &mut item);
            if params.is_empty() {
                insert!(item, "params" => object!());
            }
            item
        });
        insert!(task, "overrides" => overrides.collect::<Vec<_>>());
        task
    }
}

/// Adds the parameters to a task or an override.
fn write_params(params: &Params, value: &mut Value) {
    let mut fixed = Map::new();
    let mut inputs = Map::new();
    for (name, param) in params {
        match param {
            Param::Fixed(value) => fixed.insert(name.clone(), value.clone()),
            Param::Input(input) => inputs.insert(name.clone(), input.clone()),
        };
    }
    let non_empty = |params: Map<_, _>| (!params.is_empty()).then_some(params);
    insert!(
        *value,
        "params" => @if_some non_empty(fixed),
        "inputs" => @if_some non_empty(inputs),
    );
}

/// Merges parameters like v1, which replaces everything except for objects.
fn merge(current: &mut ParamsV1, new: &ParamsV1) -> Result<()> {
    for (name, new) in new {
        match current.get_mut(name) {
            Some(Value::Object(current)) if are_objects(current, new)? => {
                merge(current, new.as_object().unwrap_or(&Map::new()))?;
            }
            Some(current) => *current = new.clone(),
            None => {
                current.insert(name.clone(), new.clone());
            }
        }
    }
    Ok(())
}

/// Converts the parameters of a task whose first active variant applies.
fn convert_first(
    base: &ParamsV1,
    variants: &[(Option<Value>, &ParamsV1)],
) -> Result<(Params, Vec<(Value, Params)>)> {
    let mut results = Vec::new();
    for (_, params) in variants {
        let mut merged = base.clone();
        merge(&mut merged, params)?;
        results.push(convert_params(&[&merged], 0)?);
    }

    // One of the overrides always applies, so the task itself only needs parameters that they can
    // change to the results. If the last variant has no condition, all of its parameters may be
    // among them. The own parameters of the task are otherwise the most similar to the original,
    // but they are never used as they are, which is why they do not have to be valid.
    let mut params = match variants {
        [.., (None, _)] => results[results.len() - 1].clone(),
        _ => convert_params(&[base], 0).unwrap_or_default(),
    };
    params.retain(|name, param| {
        let mut results = results.iter().map(|result| result.get(name));
        results.all(|result| result.is_some_and(|result| param.can_change_to(result)))
    });

    let conditions = variants
        .iter()
        .filter_map(|(condition, _)| condition.clone());
    let conditions: Vec<_> = conditions.collect();
    let none_met = object!("not" => combine("any", conditions.clone()));
    let conditions = conditions.into_iter().chain(once(none_met));
    let overrides = conditions.zip(results).map(|(condition, mut result)| {
        result.retain(|name, param| params.get(name) != Some(param));
        (condition, result)
    });
    let overrides = overrides.collect();
    Ok((params, overrides))
}

/// Converts the parameters of a task whose active variants all apply, in order.
fn convert_merge(
    base: &ParamsV1,
    variants: Vec<(Option<Value>, &ParamsV1)>,
) -> Result<(Params, Vec<(Value, Params)>)> {
    let mut base = base.clone();
    let mut conditions = Vec::new();
    let mut layers: Vec<ParamsV1> = Vec::new();
    for (condition, params) in variants {
        if let Some(condition) = condition {
            conditions.push(condition);
            layers.push(params.clone());
            continue;
        }
        // It always replaces what the variants before it set.
        for (name, value) in params {
            let is_object = matches!(Template::deserialize(value)?, Template::Object(_));
            for layer in &mut layers {
                ensure!(
                    layer.shift_remove(name).is_none() || !is_object,
                    "`{name}` is merged from several variants, move the ones without a condition \
                     to the front"
                );
            }
        }
        merge(&mut base, params)?;
    }

    let layers: Vec<_> = once(&base).chain(&layers).collect();
    let mut layers = (0..layers.len())
        .map(|i| convert_params(&layers, i))
        .collect::<Result<Vec<_>>>()?;
    replace_inputs(&mut layers)?;
    let params = layers.remove(0);
    Ok((params, conditions.into_iter().zip(layers).collect()))
}

/// Makes each input replace the ones for the same parameter in the layers before it.
///
/// Config v2 would only change the fields that the input contains.
fn replace_inputs(layers: &mut [Params]) -> Result<()> {
    let is_selection =
        |param: &Param| matches!(param, Param::Input(input) if input.get("options").is_some());
    let selections: BTreeSet<String> = layers
        .iter()
        .flatten()
        .filter(|(_, param)| is_selection(param))
        .map(|(name, _)| name.clone())
        .collect();
    for (name, param) in layers.iter_mut().flatten() {
        // A number would be read as the position of an option.
        if selections.contains(name)
            && let Param::Input(input) = param
            && let Some(Value::String(default)) = input.get("default").cloned()
        {
            *input = object!(
                "description" => @if_some input.get("description").cloned(),
                "options" => vec![default],
                "default_index" => 1,
                "allow_custom" => true,
            );
        }
    }

    for i in 1..layers.len() {
        let (before, after) = layers.split_at_mut(i);
        for (name, param) in &mut after[0] {
            for current in before.iter().filter_map(|params| params.get(name)) {
                let (Param::Input(fields), Param::Input(input)) = (current, &mut *param) else {
                    continue;
                };
                let defaults = [
                    ("allow_custom", Value::from(false)),
                    ("description", name.as_str().into()),
                ];
                for (field, default) in defaults {
                    if fields.get(field).is_some() && input.get(field).is_none() {
                        MapOps::insert(input, field, default);
                    }
                }
                ensure!(
                    current.can_change_to(param),
                    "`{name}`: a variant replaces the question by one of another type or without a \
                     default, which config v2 cannot do"
                );
            }
        }
    }
    Ok(())
}

impl Param {
    /// Returns whether the result is exactly `new` if an override contains it.
    fn can_change_to(&self, new: &Self) -> bool {
        match (self, new) {
            (Self::Fixed(current @ Value::Object(_)), Self::Fixed(new @ Value::Object(_))) => {
                current.join(new) == *new
            }
            (Self::Input(current), Self::Input(new)) => {
                // Only the description may stay the same without harm.
                let is_kept = |name| current.get(name).is_some() && new.get(name).is_none();
                input_type(current) == input_type(new)
                    && !is_kept("default")
                    && !is_kept("allow_custom")
            }
            _ => true,
        }
    }
}

/// Returns the type of the answer to an input, and whether it is a selection.
fn input_type(input: &Value) -> (&'static str, bool) {
    let options = input.get("options");
    let option = options.and_then(|options| options.get(0));
    let option = option.map(|option| option.get("value").unwrap_or(option));
    let kind = match input.get("default").or(option) {
        Some(Value::Bool(_)) => "bool",
        Some(Value::Number(number)) if number.is_f64() => "float",
        Some(Value::Number(_)) => "int",
        _ => "string",
    };
    (kind, options.is_some())
}

/// Converts one of the layers that are merged to the parameters of a task.
fn convert_params(layers: &[&ParamsV1], index: usize) -> Result<Params> {
    let mut params = Params::new();
    for (name, value) in layers[index] {
        let param = convert_param(name, value.clone(), layers, index);
        if let Some(param) = param.with_context(|| format!("`{name}`"))? {
            params.insert(name.clone(), param);
        }
    }
    Ok(params)
}

/// Converts a parameter, or returns `None` if it is not set because of its `deps`.
fn convert_param(
    name: &str,
    mut value: Value,
    layers: &[&ParamsV1],
    index: usize,
) -> Result<Option<Param>> {
    let mut template = Template::deserialize(&value)?;
    let mut earlier = layers[..index].iter().filter_map(|params| params.get(name));
    let mut is_merged = true;
    if let Template::Optional { conditions, .. } = &template {
        let is_met = is_met(conditions, layers, index)?;
        if let Some(fields) = value.as_object_mut() {
            fields.retain(|name, _| name != "deps" && name != "conditions");
        }
        // Even if they are not met, it replaces the parameter of the layers before it.
        ensure!(
            is_met || earlier.next().is_none(),
            "it removes the parameter of the task, because its `deps` are not met. Config v2 can \
             only change it"
        );
        if !is_met {
            return Ok(None);
        }
        template = Template::deserialize(&value)?;
        is_merged = false;
    }
    if matches!(template, Template::Object(_)) {
        for earlier in earlier {
            let is_object = matches!(Template::deserialize(earlier)?, Template::Object(_));
            ensure!(
                is_object && is_merged || !earlier.is_object(),
                "it replaces an object because of `deps`, but config v2 merges them"
            );
        }
    }
    if matches!(template, Template::Input(_)) {
        return Ok(Some(Param::Input(convert_input(&value))));
    }
    ensure!(
        !has_input(&template),
        "config v2 only asks for strings, numbers and bools that are not part of a list or an object"
    );
    Ok(Some(Param::Fixed(value)))
}

/// Decides `deps` of a parameter, which refer to other parameters of the task.
fn is_met(
    conditions: &StringMap<MAAPrimitive>,
    layers: &[&ParamsV1],
    index: usize,
) -> Result<bool> {
    let mut is_met = true;
    for (name, expected) in conditions {
        let mut results = Vec::new();
        for value in layers.iter().filter_map(|params| params.get(name)) {
            results.push(match Template::deserialize(value)? {
                Template::Input(_) | Template::Optional { .. } => None,
                value => Some(value == *expected),
            });
        }
        if !layers[0].contains_key(name) && !layers[index].contains_key(name) {
            // At most, another variant sets it.
            results.push(Some(false));
        }
        let first = results[0];
        match first.filter(|_| results.iter().all(|result| *result == first)) {
            Some(result) => is_met &= result,
            None => bail!(
                "it depends on `{name}`, which is not known before the run. Config v2 has no \
                 conditions between parameters"
            ),
        }
    }
    Ok(is_met)
}

fn has_input(template: &Template) -> bool {
    match template {
        Template::Array(items) => items.iter().any(has_input),
        Template::Object(fields) => fields.values().any(has_input),
        Template::Input(_) | Template::Optional { .. } => true,
        Template::Primitive(_) => false,
    }
}

/// Returns whether v1 merges two values instead of replacing the first one.
fn are_objects(current: &ParamsV1, new: &Value) -> Result<bool> {
    let current = Template::deserialize(current)?;
    let new = Template::deserialize(new)?;
    Ok(matches!(
        (current, new),
        (Template::Object(_), Template::Object(_))
    ))
}

/// Converts the fields of an input.
fn convert_input(value: &Value) -> Value {
    let mut input = object!();
    let get = |name| value.get(name).filter(|value| !value.is_null()).cloned();
    let (default, options) = (get("default"), get("alternatives"));
    // Without a default, v1 asks for a string.
    let is_untyped = default.is_none() && options.is_none();
    insert!(
        input,
        "type" => @if_some is_untyped.then_some("string"),
        "description" => @if_some get("description"),
        "default" => @if_some default,
    );
    if let Some(options) = options {
        let options = options.as_array().into_iter().flatten().map(|option| {
            let description = option.get("desc").cloned();
            match option.get("value") {
                Some(value) => object!(
                    "value" => value.clone(),
                    "description" => @if_some description,
                ),
                None => option.clone(),
            }
        });
        insert!(
            input,
            "options" => options.collect::<Vec<_>>(),
            // v1 falls back to the first one.
            "default_index" => get("default_index").unwrap_or(1.into()),
            "allow_custom" => @if_some get("allow_custom"),
        );
    }
    input
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::collections::BTreeMap;

    use jiff::Timestamp;
    use maa_config::{
        Report, TaskContext,
        task::{EvaluateArgs, TaskOutcome},
    };
    use maa_executor::Login;
    use maa_question::Resolver;
    use serde_json::json;

    use super::*;
    use crate::legacy::task::TaskConfigTemplate;

    fn migrate(yaml: &str) -> Result<(Value, Vec<String>)> {
        let mut notes = Vec::new();
        let converted = convert(yaml_serde::from_str(yaml)?, &mut notes)?;
        Ok((converted, notes))
    }

    /// Returns the tasks that MaaCore gets from v1, with all questions answered by default.
    fn evaluate_v1(yaml: &str) -> (TaskContext, Vec<(TaskType, Value)>) {
        let file: TaskConfigTemplate = yaml_serde::from_str(yaml).unwrap();
        let file = file.init().unwrap();
        let mut context = TaskContext {
            client_type: file.client_type,
            ..TaskContext::default()
        };
        let mut tasks = Vec::new();
        for mut task in file.tasks {
            if task.params.get("report_to_penguin") == Some(&true.into()) {
                let id = task.params.get("penguin_id");
                let id = id.and_then(Value::as_str).map(str::to_owned);
                context.penguin = Some(Report { id });
            }
            let enable = task.params.as_object_mut().unwrap().remove("enable");
            if enable != Some(false.into()) {
                tasks.push((task.task_type, task.params));
            }
        }
        (context, tasks)
    }

    fn evaluate_v2(value: &Value, context: &TaskContext) -> Vec<(TaskType, Value)> {
        let file = TaskFile::deserialize(value).unwrap();
        let args = EvaluateArgs {
            context,
            now: Timestamp::now(),
            is_side_story_open: &|| unreachable!(),
            answers: &BTreeMap::new(),
            config_dir: maa_dirs::config(),
        };
        let accounts = file.evaluate(&args, &mut Resolver::batch()).unwrap();
        let client = context.client_type.to_str();
        let mut tasks = Vec::new();
        for account in accounts {
            if let Some(Login { account }) = account.login {
                let params = object!(
                    "start_game_enabled" => true,
                    "client_type" => client,
                    "account_name" => @if_some account,
                );
                tasks.push((TaskType::StartUp, params));
            }
            for task in account.tasks {
                if let TaskOutcome::Planned { params, .. } = task.outcome {
                    let mut params = serde_json::to_value(params.as_params()).unwrap();
                    params.as_object_mut().unwrap().remove("enable");
                    tasks.push((task.kind, params));
                }
            }
        }
        if file.close_game() {
            tasks.push((TaskType::CloseDown, object!("client_type" => client)));
        }
        tasks
    }

    /// Checks that the migrated file does the same as the original, and that it is as expected.
    #[track_caller]
    fn assert_migrates(yaml: &str, expected: Value) {
        let (converted, notes) = migrate(yaml).unwrap();
        let (context, tasks) = evaluate_v1(yaml);
        assert_eq!(
            notes[0],
            format!(
                "`client_type` of the profile must be `{}`",
                context.client_type
            )
        );
        assert_eq!(evaluate_v2(&converted, &context), tasks);
        assert_eq!(converted, expected);
    }

    #[test]
    fn start_and_close() {
        // An own task that does nothing else is replaced.
        let expected = json!({
            "version": 2,
            "start_game": true,
            "close_game": true,
            "tasks": [{"type": "Award"}],
        });
        for yaml in [
            "{ startup: true, closedown: true, tasks: [{ type: Award }] }",
            "
client_type: YoStarEN
tasks:
  - type: StartUp
    params: { enable: true, client_type: YoStarEN, start_game_enabled: true }
  - type: Award
  - type: CloseDown
",
            // Both are enabled by the options.
            "
startup: true
closedown: true
tasks:
  - { type: StartUp, params: { enable: false } }
  - type: Award
  - { type: CloseDown, params: { enable: { default: false } } }
",
        ] {
            assert_migrates(yaml, expected.clone());
        }

        for (yaml, start_game, close_game) in [
            ("tasks: [{ type: Award }]", false, false),
            (
                "{ closedown: false, tasks: [{ type: Award }, { type: CloseDown }] }",
                false,
                true,
            ),
            // They are never executed.
            (
                "
tasks:
  - { type: CloseDown, params: { enable: false } }
  - type: Award
  - { type: StartUp, params: { enable: false, start_game_enabled: true } }
",
                false,
                false,
            ),
        ] {
            assert_migrates(
                yaml,
                json!({
                    "version": 2,
                    "start_game": start_game,
                    "close_game": close_game,
                    "tasks": [{"type": "Award"}],
                }),
            );
        }

        for params in ["{}", "{ start_game_enabled: { default: true } }"] {
            let yaml = format!("tasks: [{{ type: StartUp, params: {params} }}, {{ type: Award }}]");
            let (converted, notes) = migrate(&yaml).unwrap();
            assert_eq!(converted["start_game"], true);
            assert_eq!(converted["tasks"], json!([{"type": "Award"}]));
            assert!(notes[1].contains("is always started"), "{notes:?}");
        }
    }

    #[test]
    fn accounts_become_sessions() {
        assert_migrates(
            "
tasks:
  - { type: StartUp, params: { start_game_enabled: true, account_name: '1234' } }
  - { type: Fight, params: { stage: CE-6 } }
  - type: Award
  - { type: StartUp, params: { account_name: '5678' } }
  - { type: Fight, params: { stage: CE-6 } }
  - type: Award
  - type: CloseDown
",
            json!({
                "version": 2,
                "start_game": true,
                "close_game": true,
                "tasks": [{"type": "Fight", "params": {"stage": "CE-6"}}, {"type": "Award"}],
                "sessions": [{"account": "1234"}, {"account": "5678"}],
            }),
        );
        // The game is not closed before switching to the next account.
        let (converted, _) = migrate(
            "
tasks:
  - { type: StartUp, params: { start_game_enabled: true, account_name: '1234' } }
  - type: Award
  - type: CloseDown
  - { type: StartUp, params: { start_game_enabled: true, account_name: '5678' } }
  - type: Mall
  - type: CloseDown
",
        )
        .unwrap();
        assert_eq!(
            converted,
            json!({
                "version": 2,
                "start_game": true,
                "close_game": true,
                "sessions": [
                    {"account": "1234", "tasks": [{"type": "Award"}]},
                    {"account": "5678", "tasks": [{"type": "Mall"}]},
                ],
            })
        );
    }

    /// Conditions that are met or not at any time.
    const MET: &str = "{ type: DayMod, divisor: 1, timezone: 8 }";
    const UNMET: &str = "{ type: DateTime, end: '2020-01-01T04:00:00', timezone: 8 }";

    #[test]
    fn variants_become_overrides() {
        let met = json!({"divisor": 1, "timezone": 8});
        let unmet = json!({"date_until": "2020-01-01T04:00:00", "timezone": 8});
        let any = json!({"any": [unmet, met]});
        let not = json!({"not": any});
        for (variants, expected) in [
            // The condition only decides whether the task is executed.
            (
                "[{ condition: MET }]",
                json!({"if": met, "params": {"stage": "1-7", "series": 1}}),
            ),
            (
                "[{ condition: UNMET }, { condition: MET }]",
                json!({"if": any, "params": {"stage": "1-7", "series": 1}}),
            ),
            (
                "[{ condition: MET, params: { stage: CE-6 } }]",
                json!({"if": met, "params": {"stage": "CE-6", "series": 1}}),
            ),
            (
                "[{ condition: UNMET, params: { series: 2 } }, \
                  { condition: MET, params: { stage: CE-6 } }]",
                json!({
                    "if": any,
                    "params": {"stage": "1-7", "series": 1},
                    "overrides": [
                        {"if": unmet, "params": {"series": 2}},
                        {"if": met, "params": {"stage": "CE-6"}},
                    ],
                }),
            ),
            // The first variant applies although it changes nothing.
            (
                "[{ condition: MET }, { condition: MET, params: { stage: CE-6 } }]",
                json!({
                    "if": {"any": [met, met]},
                    "params": {"stage": "1-7", "series": 1},
                    "overrides": [
                        {"if": met, "params": {}},
                        {"if": met, "params": {"stage": "CE-6"}},
                    ],
                }),
            ),
            // The variants after the one without a condition are never active.
            (
                "[{ condition: UNMET, params: { stage: CE-6 } }, \
                  { params: { stage: CE-5 } }, { params: { stage: AP-5 } }]",
                json!({
                    "params": {"stage": "CE-5", "series": 1},
                    "overrides": [{"if": unmet, "params": {"stage": "CE-6"}}],
                }),
            ),
            // `medicine` does not apply together with the variants before.
            (
                "[{ condition: UNMET, params: { stage: CE-6 } }, \
                  { condition: MET, params: { stage: CE-5 } }, { params: { medicine: 1 } }]",
                json!({
                    "params": {"stage": "1-7", "series": 1},
                    "overrides": [
                        {"if": unmet, "params": {"stage": "CE-6"}},
                        {"if": met, "params": {"stage": "CE-5"}},
                        {"if": not, "params": {"medicine": 1}},
                    ],
                }),
            ),
            // Everything after `medicine` depends on the variant.
            (
                "[{ condition: UNMET, params: { medicine: 1, stone: { deps: { medicine: 1 }, \
                  default: 2 } } }, { params: { stone: { deps: { medicine: 1 }, default: 2 } } }]",
                json!({
                    "params": {"stage": "1-7", "series": 1},
                    "overrides": [
                        {"if": unmet, "params": {"medicine": 1}, "inputs": {"stone": {"default": 2}}},
                    ],
                }),
            ),
            // Config v2 can neither merge the questions nor the objects.
            (
                "[{ condition: UNMET, params: { stage: { alternatives: [CE-6] }, drops: { a: 1 } } }, \
                  { params: { stage: { default: CE-5 }, drops: { b: 1 } } }]",
                json!({
                    "params": {"series": 1},
                    "overrides": [
                        {
                            "if": unmet,
                            "params": {"drops": {"a": 1}},
                            "inputs": {"stage": {"options": ["CE-6"], "default_index": 1}},
                        },
                        {
                            "if": {"not": unmet},
                            "params": {"drops": {"b": 1}},
                            "inputs": {"stage": {"default": "CE-5"}},
                        },
                    ],
                }),
            ),
            // The client of the second one is never used.
            (
                "[{ params: { stage: CE-6 } }, { params: { client_type: YoStarJP } }]",
                json!({"params": {"stage": "CE-6", "series": 1}}),
            ),
        ] {
            let variants = variants.replace("UNMET", UNMET).replace("MET", MET);
            let mut task = object!("type" => "Fight");
            task.merge_from(&expected);
            assert_migrates(
                &format!(
                    "tasks: [{{ type: Fight, params: {{ stage: 1-7, series: 1 }}, \
                     variants: {variants} }}]"
                ),
                json!({"version": 2, "start_game": false, "close_game": false, "tasks": [task]}),
            );
        }
    }

    #[test]
    fn merged_variants() {
        let met = json!({"divisor": 1, "timezone": 8});
        let yaml = "
tasks:
  - type: Fight
    params: { stage: { default: 1-7, description: a stage }, drops: { '30011': 1 } }
    strategy: merge
    variants:
      - { condition: MET, params: { medicine: 3, series: 2 } }
      - { params: { series: 1, drops: { '30012': 2 } } }
      - condition: MET
        params: { stage: { alternatives: [CE-5, { value: CE-6, desc: LMB }] }, stone: 1 }
      - { condition: MET, params: { medicine: 4 } }
"
        .replace("MET", MET);
        assert_migrates(
            &yaml,
            json!({
                "version": 2,
                "start_game": false,
                "close_game": false,
                "tasks": [{
                    "type": "Fight",
                    "params": {"drops": {"30011": 1, "30012": 2}, "series": 1},
                    "inputs": {
                        "stage": {
                            "description": "a stage",
                            "options": ["1-7"],
                            "default_index": 1,
                            "allow_custom": true,
                        },
                    },
                    "override_strategy": "merge",
                    "overrides": [
                        {"if": met, "params": {"medicine": 3}},
                        {
                            "if": met,
                            "params": {"stone": 1},
                            "inputs": {
                                "stage": {
                                    "options": ["CE-5", {"value": "CE-6", "description": "LMB"}],
                                    "default_index": 1,
                                    "allow_custom": false,
                                    "description": "stage",
                                },
                            },
                        },
                        {"if": met, "params": {"medicine": 4}},
                    ],
                }],
            }),
        );
    }

    #[test]
    fn dependencies_are_decided() {
        assert_migrates(
            "
tasks:
  - type: Infrast
    params:
      mode: 10000
      filename: { deps: { mode: 10000 }, default: plan.json }
      plan_index: { conditions: { mode: 0 }, default: 1 }
      drones: { deps: { missing: 1 }, default: Money }
",
            json!({
                "version": 2,
                "start_game": false,
                "close_game": false,
                "tasks": [{
                    "type": "Infrast",
                    "params": {"mode": 10000},
                    "inputs": {"filename": {"default": "plan.json"}},
                }],
            }),
        );
        // An object with `deps` is not merged.
        assert_migrates(
            "
tasks:
  - type: Fight
    params: { medicine: 1, drops: { a: 1 } }
    variants: [{ params: { drops: { deps: { medicine: 1 }, b: 2 } } }]
",
            json!({
                "version": 2,
                "start_game": false,
                "close_game": false,
                "tasks": [{"type": "Fight", "params": {"medicine": 1, "drops": {"b": 2}}}],
            }),
        );
    }

    #[test]
    fn settings_of_the_profile_are_listed() {
        let yaml = "
client_type: YoStarJP
tasks:
  - type: Fight
    params:
      server: JP
      report_to_penguin: true
      penguin_id: { default: '1234', description: ID, deps: { report_to_penguin: true } }
      report_to_yituliu: false
  - type: Recruit
  - { type: CloseDown, params: { client_type: Official } }
";
        let (converted, notes) = migrate(yaml).unwrap();
        assert_eq!(
            converted["tasks"],
            json!([{"type": "Fight"}, {"type": "Recruit"}])
        );
        assert_eq!(notes, [
            "`client_type` of the profile must be `YoStarJP`",
            "`report_to_penguin` was only enabled for some tasks, or depended on an answer or a \
             condition. Now `report.penguin` of the profile decides for all Fight and Recruit \
             tasks. Enable it if you want to report all of them. Copy `penguin_id` of the old file \
             to its `id`",
            "Waydroid, if you use it, was stopped after a run with a CloseDown task. Now it is \
             only stopped if it was not running before. Run `maa device stop` afterwards \
             to always stop it",
        ]);

        let second = |tasks: &str| {
            let (_, notes) = migrate(&format!("tasks: [{tasks}]")).unwrap();
            assert!(notes.len() <= 2, "{notes:?}");
            notes.into_iter().nth(1).unwrap_or_default()
        };
        assert_eq!(second("{ type: Award }"), "");
        assert_eq!(
            second("{ type: CloseDown, params: { enable: false } }, { type: Award }"),
            ""
        );
        let (_, notes) =
            migrate("{ closedown: false, tasks: [{ type: Award }, { type: CloseDown }] }").unwrap();
        assert!(notes[1].contains("to `keep`"), "{notes:?}");
        for (params, expected) in [
            (
                "report_to_penguin: true",
                "`report.penguin` of the profile must be enabled",
            ),
            ("report_to_yituliu: false", ""),
            (
                "report_to_yituliu: { default: false }",
                "`report_to_yituliu` was only enabled for some",
            ),
            (
                "client_type: txwy, report_to_penguin: true",
                "`report_to_penguin` is removed",
            ),
            (
                "server: US",
                "`server` is removed. It is always `CN` for `Official`",
            ),
        ] {
            let note = second(&format!("{{ type: Fight, params: {{ {params} }} }}"));
            assert!(
                note.starts_with(expected) && note.is_empty() == expected.is_empty(),
                "{note}"
            );
        }
        // The variant without a condition always replaces it.
        assert_eq!(
            second(
                "{ type: Fight, params: { report_to_penguin: true }, \
                 variants: [{ params: { report_to_penguin: false } }] }"
            ),
            ""
        );
    }

    #[test]
    fn rejects_what_it_cannot_convert() {
        let start_up = |params: &str| {
            format!("{{ type: StartUp, params: {{ start_game_enabled: true, {params} }} }}")
        };
        let conditional = format!("variants: [{{ condition: {MET} }}]");
        for (yaml, expected) in [
            (
                format!(
                    "tasks: [{}]",
                    start_up("client_type: { alternatives: [Official] }")
                ),
                "`tasks[0]`: config v2 takes the client from the profile",
            ),
            (
                format!(
                    "tasks: [{}, {{ type: Fight, params: {{ client_type: txwy }} }}]",
                    start_up("client_type: YoStarEN")
                ),
                "`tasks[1]`: the client `txwy` differs from `YoStarEN`",
            ),
            (
                format!(
                    "tasks: [{}]",
                    start_up("account_name: { alternatives: ['1'] }")
                ),
                "`account_name` depends on an answer or a condition",
            ),
            (
                format!(
                    "tasks: [{{ type: Award }}, {}]",
                    start_up("account_name: '1'")
                ),
                "the tasks before the first `account_name` have no account",
            ),
            (
                format!(
                    "tasks: [{}, {}]",
                    start_up("account_name: '1'"),
                    start_up("")
                ),
                "each of them needs one",
            ),
            (
                format!(
                    "{{ client_type: YoStarEN, tasks: [{}, {{ type: Award }}] }}",
                    start_up("account_name: '1'")
                ),
                "`YoStarEN` does not support switching accounts",
            ),
            (
                format!("{{ startup: true, tasks: [{{ type: StartUp, {conditional} }}] }}"),
                "a StartUp task is added whenever",
            ),
            (
                format!(
                    "tasks: [{{ type: CloseDown, {conditional} }}, {{ type: Award }}, {{ type: CloseDown, params: {{ enable: false }} }}]"
                ),
                "a CloseDown task is enabled if one before it is",
            ),
            (
                format!(
                    "tasks: [{}]",
                    start_up("account_name: '1', enable: { default: true }")
                ),
                "has to be executed regardless of conditions and answers",
            ),
            ("tasks: []".to_owned(), "there are no tasks"),
            (
                "{ startup: true, closedown: true, tasks: [] }".to_owned(),
                "there is nothing to do besides starting or closing the game",
            ),
            (
                format!("tasks: [{{ type: StartUp, {conditional} }}, {{ type: Award }}]"),
                "config v2 has no StartUp task",
            ),
            (
                "tasks: [{ type: Award }, { type: StartUp }]".to_owned(),
                "config v2 has no StartUp task",
            ),
            (
                "tasks: [{ type: StartUp, params: { enable: { default: true } } }]".to_owned(),
                "config v2 has no StartUp task",
            ),
            (
                format!("tasks: [{{ type: Award }}, {{ type: CloseDown, {conditional} }}]"),
                "config v2 has no CloseDown task",
            ),
            (
                "tasks: [{ type: CloseDown }, { type: Award }]".to_owned(),
                "config v2 has no CloseDown task",
            ),
            (
                format!(
                    "tasks: [{{ type: Fight, params: {{ client_type: txwy }}, {conditional} }}]"
                ),
                "Write `client_type: txwy` at the top level of the file",
            ),
            (
                format!(
                    "
tasks:
  - type: Fight
    strategy: merge
    variants:
      - {{ condition: {MET}, params: {{ medicine: {{ default: 1 }} }} }}
      - {{ condition: {MET}, params: {{ medicine: {{ alternatives: [2, 3] }} }} }}
"
                ),
                "`medicine`: a variant replaces the question",
            ),
            (
                format!(
                    "
tasks:
  - type: Fight
    params: {{ stage: {{ default: 1-7 }} }}
    strategy: merge
    variants:
      - {{ condition: {MET}, params: {{ stage: {{ description: a stage }} }} }}
      - {{ condition: {MET} }}
"
                ),
                "`stage`: a variant replaces the question",
            ),
            (
                format!(
                    "
tasks:
  - type: Fight
    params: {{ drops: {{ a: 1 }}, medicine: 1 }}
    strategy: merge
    variants:
      - {{ condition: {MET}, params: {{ drops: {{ deps: {{ medicine: 1 }}, b: 1 }} }} }}
      - {{ condition: {MET} }}
"
                ),
                "`drops`: it replaces an object because of `deps`",
            ),
            (
                "tasks: [{ type: Award }, { type: Fight, params: { times: '1' } }]".to_owned(),
                "tasks[1]: params.times: invalid type: string \"1\", expected i64",
            ),
            (
                "tasks: [{ type: Fight, params: { drops: { '30012': { default: 1 } } } }]"
                    .to_owned(),
                "config v2 only asks for strings, numbers and bools",
            ),
            (
                "
tasks:
  - type: Mall
    params: { shopping: { default: true }, blacklist: { deps: { shopping: true }, default: a } }
"
                .to_owned(),
                "it depends on `shopping`, which is not known before the run",
            ),
            (
                format!(
                    "
tasks:
  - type: Fight
    params: {{ stone: {{ deps: {{ medicine: 1 }}, default: 1 }} }}
    strategy: merge
    variants:
      - {{ condition: {MET}, params: {{ medicine: 1 }} }}
      - {{ condition: {MET} }}
"
                ),
                "it depends on `medicine`",
            ),
            (
                "
tasks:
  - type: Fight
    params: { stone: 1 }
    strategy: merge
    variants:
      - { condition: MET, params: { stone: { deps: { medicine: 1 }, default: 2 } } }
      - { condition: MET }
"
                .replace("MET", MET),
                "`stone`: it removes the parameter of the task",
            ),
            (
                format!(
                    "
tasks:
  - type: Fight
    strategy: merge
    variants:
      - {{ condition: {MET}, params: {{ drops: {{ a: 1 }} }} }}
      - {{ params: {{ drops: {{ a: 2 }} }} }}
"
                ),
                "`drops` is merged from several variants",
            ),
        ] {
            let error = format!("{:#}", migrate(&yaml).unwrap_err());
            assert!(error.contains(expected), "{yaml}\n{error}");
        }
    }

    #[test]
    fn example() {
        let example = include_str!("../../../../fixtures/v1/task.yml");
        let question = example.find("      client_type:").unwrap();
        let next = example.find("  - type: Fight").unwrap();
        let yaml = format!(
            "{}      client_type: Official\n{}",
            &example[..question],
            &example[next..]
        );
        let (converted, _) = migrate(&yaml).unwrap();
        let (context, tasks) = evaluate_v1(&yaml);
        assert_eq!(evaluate_v2(&converted, &context), tasks);
    }
}
