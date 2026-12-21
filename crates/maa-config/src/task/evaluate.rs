use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use jiff::{Timestamp, tz};
use maa_daemon::{SessionPlan, TaskPlan, TaskPosition};
use maa_question::Resolver;
use maa_str_ext::ToUtf8String;
use maa_task_params::ResolveError;
use maa_types::{ClientType, TaskType};
use serde_json::{Map, Value};

use super::{
    Accounts, Condition, OverrideStrategy, Task, TaskFile,
    condition::Clock,
    params::{self, WrongType},
};
use crate::TaskContext;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// A task file with all conditions decided and all questions answered.
#[derive(Clone, Debug, PartialEq)]
pub struct Evaluated {
    /// Empty if there is nothing to do.
    pub sessions: Vec<SessionPlan>,
    pub close_game: bool,
    /// How the sessions came about, for each account in the file.
    pub accounts: Vec<AccountReport>,
    pub warnings: Vec<Warning>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AccountReport {
    /// Already masked. `None` if neither the task file nor the profile selects an account.
    pub account: Option<String>,
    /// All tasks in the file for this account, including skipped ones.
    pub tasks: Vec<TaskReport>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TaskReport {
    pub name: Option<String>,
    pub task_type: TaskType,
    pub condition: Option<Condition>,
    pub outcome: TaskOutcome,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TaskOutcome {
    Skipped(SkipReason),
    Planned {
        /// Where the task with its final parameters is in [`Evaluated::sessions`].
        position: TaskPosition,
        /// Indices of the overrides that were applied.
        overrides: Vec<usize>,
        /// The questions answered to resolve the parameters.
        answers: Vec<Answer>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    ConditionNotMet,
    /// The parameter `enable` is false.
    Disabled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub id: Option<String>,
    /// Names the parameter unless the input has its own description.
    pub description: Option<String>,
    pub source: AnswerSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnswerSource {
    CommandLine,
    /// `set` of the session.
    Session,
    Terminal,
    Default,
}

/// Something that is probably a mistake but does not prevent the run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Warning {
    /// No question with this id was asked. `session` is `None` for the command line.
    UnusedAnswer { session: Option<usize>, id: String },
    UnknownParameter {
        task: TaskLocation,
        task_type: TaskType,
        name: String,
    },
    /// The profile selects an account, but the tasks run with whatever account is logged in.
    AccountNotSwitched,
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnusedAnswer { session, id } => {
                write!(
                    f,
                    "the answer to `{id}` in {} is not used",
                    origin(*session)
                )
            }
            Self::UnknownParameter {
                task,
                task_type,
                name,
            } => write!(f, "{task}: unknown parameter `{name}` of {task_type}"),
            Self::AccountNotSwitched => f.write_str(
                "the account of the profile is not switched to because no StartUp task runs",
            ),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum EvaluateError {
    #[error("{0} does not support switching accounts")]
    AccountNotSupported(ClientType),
    /// `session` is `None` for the command line.
    #[error("no input has the id `{id}` answered in {}", origin(*.session))]
    UnknownAnswer { session: Option<usize>, id: String },
    #[error("{0}: the first task of a session must be a StartUp task if `start_game` is false")]
    MissingStartUp(TaskLocation),
    #[error("{task}: failed to resolve the parameters")]
    Params {
        task: TaskLocation,
        source: ResolveError,
    },
    #[error("{task}: `{name}` must be {expected}")]
    WrongType {
        task: TaskLocation,
        name: String,
        expected: &'static str,
    },
    #[error("{task}: the path of `filename` is not valid UTF-8")]
    Filename {
        task: TaskLocation,
        source: maa_str_ext::Error,
    },
    #[error("failed to check for an open side story")]
    SideStory(#[source] BoxError),
}

fn origin(session: Option<usize>) -> String {
    match session {
        Some(session) => format!("`sessions[{session}].set`"),
        None => "the command line".to_owned(),
    }
}

/// Where a task is written in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskLocation {
    /// The session for which the task is evaluated.
    pub session: Option<usize>,
    /// Whether the task is in the top-level `tasks`.
    pub top_level: bool,
    pub index: usize,
}

impl fmt::Display for TaskLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            session,
            top_level,
            index,
        } = self;
        match session {
            None => write!(f, "`tasks[{index}]`"),
            Some(session) if *top_level => write!(f, "`tasks[{index}]` for `sessions[{session}]`"),
            Some(session) => write!(f, "`sessions[{session}].tasks[{index}]`"),
        }
    }
}

/// Hides most of an account or a report id, for output that users may share.
pub fn mask(secret: &str) -> String {
    let len = secret.chars().count();
    secret
        .chars()
        .enumerate()
        .map(|(i, c)| match i {
            _ if len > 2 && (i == 0 || i == len - 1) => c,
            _ => '*',
        })
        .collect()
}

/// The part of a task file that belongs to one account.
struct AccountTasks<'a> {
    session: Option<usize>,
    account: Option<&'a str>,
    set: Option<&'a BTreeMap<String, String>>,
    tasks: &'a [Task],
    top_level: bool,
}

impl TaskFile {
    /// Decides all conditions at `now` and resolves the parameters of each account on its own.
    ///
    /// Questions are answered by `answers` from the command line, then by `set` of the session,
    /// then by the fallback of `resolver`, whose presets are replaced. `side_story` tells whether a
    /// side story is open for the client at the given time. It is called at most once, and only if
    /// a condition depends on it.
    pub fn evaluate(
        &self,
        context: &TaskContext,
        now: Timestamp,
        answers: &BTreeMap<String, String>,
        resolver: &mut Resolver<'_>,
        side_story: impl FnMut(ClientType, Timestamp) -> Result<bool, BoxError>,
    ) -> Result<Evaluated, EvaluateError> {
        let accounts = self.accounts(context);
        let client_type = context.client_type;
        if matches!(client_type, ClientType::YoStarEN | ClientType::YoStarJP)
            && accounts.iter().any(|account| account.account.is_some())
        {
            return Err(EvaluateError::AccountNotSupported(client_type));
        }
        check_answer_ids(&accounts, answers)?;

        let mut evaluation = Evaluation {
            start_game: self.start_game,
            clock: Clock {
                now,
                client_type,
                local: tz::TimeZone::system(),
            },
            side_story,
            is_side_story_open: None,
            answers,
            asked: BTreeSet::new(),
            sessions: Vec::new(),
            warnings: Vec::new(),
        };
        resolver.take_answered();
        let reports = accounts
            .iter()
            .map(|account| evaluation.evaluate_account(context, account, resolver))
            .collect::<Result<_, _>>()?;

        let Evaluation {
            asked,
            sessions,
            mut warnings,
            ..
        } = evaluation;
        warnings.extend(unused_answers(&accounts, answers, &asked));
        if matches!(self.accounts, Accounts::Default(_))
            && context.account.is_some()
            && !sessions.is_empty()
            && sessions.iter().all(|session| session.setup.is_none())
        {
            warnings.push(Warning::AccountNotSwitched);
        }

        Ok(Evaluated {
            sessions,
            close_game: self.close_game,
            accounts: reports,
            warnings,
        })
    }

    fn accounts<'a>(&'a self, context: &'a TaskContext) -> Vec<AccountTasks<'a>> {
        match &self.accounts {
            Accounts::Default(tasks) => vec![AccountTasks {
                session: None,
                account: context.account.as_deref(),
                set: None,
                tasks,
                top_level: true,
            }],
            Accounts::Sessions { shared, sessions } => sessions
                .iter()
                .enumerate()
                .map(|(i, session)| AccountTasks {
                    session: Some(i),
                    account: Some(&session.account),
                    set: Some(&session.set),
                    tasks: session.tasks.as_ref().unwrap_or(shared),
                    top_level: session.tasks.is_none(),
                })
                .collect(),
        }
    }
}

/// Checks that every answer belongs to an input, whether or not the input is reached this time.
fn check_answer_ids(
    accounts: &[AccountTasks<'_>],
    answers: &BTreeMap<String, String>,
) -> Result<(), EvaluateError> {
    let mut all_ids = BTreeSet::new();
    for account in accounts {
        let ids: BTreeSet<&str> = account
            .tasks
            .iter()
            .flat_map(|task| {
                let overrides = task.overrides.iter().map(|item| &item.params);
                std::iter::once(&task.params).chain(overrides)
            })
            .flat_map(|params| params.input_ids())
            .collect();
        let mut set = account.set.into_iter().flat_map(BTreeMap::keys);
        if let Some(id) = set.find(|id| !ids.contains(id.as_str())) {
            return Err(EvaluateError::UnknownAnswer {
                session: account.session,
                id: id.clone(),
            });
        }
        all_ids.extend(ids);
    }
    match answers.keys().find(|id| !all_ids.contains(id.as_str())) {
        Some(id) => Err(EvaluateError::UnknownAnswer {
            session: None,
            id: id.clone(),
        }),
        None => Ok(()),
    }
}

fn unused_answers(
    accounts: &[AccountTasks<'_>],
    answers: &BTreeMap<String, String>,
    asked: &BTreeSet<(Option<usize>, String)>,
) -> Vec<Warning> {
    let from_sessions = accounts.iter().flat_map(|account| {
        let ids = account.set.into_iter().flat_map(BTreeMap::keys);
        ids.map(|id| (account.session, id.clone()))
            .filter(|answer| !asked.contains(answer))
    });
    let from_command_line = answers
        .keys()
        .filter(|id| !asked.iter().any(|(_, asked)| asked == *id))
        .map(|id| (None, id.clone()));
    from_sessions
        .chain(from_command_line)
        .map(|(session, id)| Warning::UnusedAnswer { session, id })
        .collect()
}

struct Evaluation<'a, S> {
    start_game: bool,
    clock: Clock,
    side_story: S,
    is_side_story_open: Option<bool>,
    answers: &'a BTreeMap<String, String>,
    /// The ids of answered questions and the sessions in which they were asked.
    asked: BTreeSet<(Option<usize>, String)>,
    sessions: Vec<SessionPlan>,
    warnings: Vec<Warning>,
}

enum Resolved {
    Skipped(SkipReason),
    Task {
        plan: TaskPlan,
        overrides: Vec<usize>,
        answers: Vec<Answer>,
    },
}

impl<S: FnMut(ClientType, Timestamp) -> Result<bool, BoxError>> Evaluation<'_, S> {
    fn evaluate_account(
        &mut self,
        context: &TaskContext,
        account: &AccountTasks<'_>,
        resolver: &mut Resolver<'_>,
    ) -> Result<AccountReport, EvaluateError> {
        let context = TaskContext {
            account: account.account.map(str::to_owned),
            ..context.clone()
        };
        let masked_account = account.account.map(mask);

        let answers = account.set.into_iter().flatten().chain(self.answers);
        resolver.set_presets(
            answers
                .map(|(id, answer)| (id.clone(), answer.clone()))
                .collect(),
        );
        resolver.set_heading(match (account.session, &masked_account) {
            (Some(_), Some(account)) => Some(format!("Account {account}")),
            _ => None,
        });

        let mut current_session = None;
        let mut tasks = Vec::with_capacity(account.tasks.len());
        for (index, task) in account.tasks.iter().enumerate() {
            let location = TaskLocation {
                session: account.session,
                top_level: account.top_level,
                index,
            };
            let outcome = match self.resolve_task(&context, location, task, resolver)? {
                Resolved::Skipped(reason) => TaskOutcome::Skipped(reason),
                Resolved::Task {
                    plan,
                    overrides,
                    answers,
                } => TaskOutcome::Planned {
                    position: self.add_task(&context, location, plan, &mut current_session)?,
                    overrides,
                    answers,
                },
            };
            tasks.push(TaskReport {
                name: task.name.clone(),
                task_type: task.task_type,
                condition: task.condition.clone(),
                outcome,
            });
        }
        Ok(AccountReport {
            account: masked_account,
            tasks,
        })
    }

    fn resolve_task(
        &mut self,
        context: &TaskContext,
        location: TaskLocation,
        task: &Task,
        resolver: &mut Resolver<'_>,
    ) -> Result<Resolved, EvaluateError> {
        if let Some(condition) = &task.condition
            && !self.is_met(condition)?
        {
            return Ok(Resolved::Skipped(SkipReason::ConditionNotMet));
        }

        let mut template = task.params.clone();
        let mut overrides = Vec::new();
        for (i, item) in task.overrides.iter().enumerate() {
            if self.is_met(&item.condition)? {
                template.merge_from(&item.params);
                overrides.push(i);
                if task.override_strategy == OverrideStrategy::First {
                    break;
                }
            }
        }

        let mut params = template
            .resolve(resolver)
            .map_err(|source| EvaluateError::Params {
                task: location,
                source,
            })?;
        let answers = self.take_answers(location.session, resolver);
        self.check_params(location, task.task_type, &params)?;
        if params.get("enable") == Some(&Value::Bool(false)) {
            return Ok(Resolved::Skipped(SkipReason::Disabled));
        }
        resolve_filename(task.task_type, &mut params).map_err(|source| {
            EvaluateError::Filename {
                task: location,
                source,
            }
        })?;
        context.fill(task.task_type, &mut params);
        Ok(Resolved::Task {
            plan: TaskPlan {
                name: task.name.clone(),
                task_type: task.task_type,
                params,
            },
            overrides,
            answers,
        })
    }

    /// Adds a task to the plan, starting a new session before the first task and at every StartUp.
    fn add_task(
        &mut self,
        context: &TaskContext,
        location: TaskLocation,
        plan: TaskPlan,
        current_session: &mut Option<usize>,
    ) -> Result<TaskPosition, EvaluateError> {
        if plan.task_type == TaskType::StartUp {
            let session = self.start_session(context, Some(plan));
            *current_session = Some(session);
            return Ok(TaskPosition::Setup { session });
        }

        let session = match *current_session {
            Some(session) => session,
            None if self.start_game => self.start_session(context, Some(start_up(context))),
            None if location.session.is_some() => {
                return Err(EvaluateError::MissingStartUp(location));
            }
            None => self.start_session(context, None),
        };
        *current_session = Some(session);
        let tasks = &mut self.sessions[session].tasks;
        tasks.push(plan);
        Ok(TaskPosition::Task {
            session,
            index: tasks.len() - 1,
        })
    }

    fn start_session(&mut self, context: &TaskContext, setup: Option<TaskPlan>) -> usize {
        self.sessions.push(SessionPlan {
            // Without a setup, the tasks may run with another account.
            name: setup.as_ref().and(context.account.as_deref()).map(mask),
            setup,
            tasks: Vec::new(),
        });
        self.sessions.len() - 1
    }

    fn is_met(&mut self, condition: &Condition) -> Result<bool, EvaluateError> {
        let Self {
            clock,
            side_story,
            is_side_story_open,
            ..
        } = self;
        condition.is_met(clock, &mut || {
            if let Some(is_open) = *is_side_story_open {
                return Ok(is_open);
            }
            let is_open =
                side_story(clock.client_type, clock.now).map_err(EvaluateError::SideStory)?;
            *is_side_story_open = Some(is_open);
            Ok(is_open)
        })
    }

    fn take_answers(&mut self, session: Option<usize>, resolver: &mut Resolver<'_>) -> Vec<Answer> {
        let answered = resolver.take_answered().into_iter();
        answered
            .map(|answered| {
                let is_from_command_line = |id: &String| self.answers.contains_key(id);
                let source = match answered.source {
                    maa_question::AnswerSource::Preset
                        if answered.id.as_ref().is_some_and(is_from_command_line) =>
                    {
                        AnswerSource::CommandLine
                    }
                    maa_question::AnswerSource::Preset => AnswerSource::Session,
                    maa_question::AnswerSource::Terminal => AnswerSource::Terminal,
                    maa_question::AnswerSource::Default => AnswerSource::Default,
                };
                if let Some(id) = &answered.id {
                    self.asked.insert((session, id.clone()));
                }
                Answer {
                    id: answered.id,
                    description: answered.description,
                    source,
                }
            })
            .collect()
    }

    fn check_params(
        &mut self,
        location: TaskLocation,
        task_type: TaskType,
        params: &Map<String, Value>,
    ) -> Result<(), EvaluateError> {
        let unknown =
            params::check(task_type, params).map_err(|WrongType { name, expected }| {
                EvaluateError::WrongType {
                    task: location,
                    name,
                    expected,
                }
            })?;
        for name in unknown {
            let warning = Warning::UnknownParameter {
                // Shared tasks are warned about once, not for each session.
                task: TaskLocation {
                    session: location.session.filter(|_| !location.top_level),
                    ..location
                },
                task_type,
                name: name.to_owned(),
            };
            if !self.warnings.contains(&warning) {
                self.warnings.push(warning);
            }
        }
        Ok(())
    }
}

fn start_up(context: &TaskContext) -> TaskPlan {
    let mut params = Map::new();
    params.insert("start_game_enabled".to_owned(), true.into());
    context.fill(TaskType::StartUp, &mut params);
    TaskPlan {
        name: None,
        task_type: TaskType::StartUp,
        params,
    }
}

/// Makes a relative `filename` absolute, because MaaCore may run in another directory.
fn resolve_filename(
    task_type: TaskType,
    params: &mut Map<String, Value>,
) -> Result<(), maa_str_ext::Error> {
    if let Some(Value::String(filename)) = params.get_mut("filename") {
        let directory = task_type.to_str().to_lowercase();
        if let Some(path) = maa_dirs::abs_config(&*filename, Some(directory)) {
            *filename = path.to_utf8_string()?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::io;

    use jiff::civil::DateTime;
    use serde_json::json;

    use super::*;

    const DAILY: &str = r#"
version: 2
close_game: true

tasks:
  - type: Fight
    params:
      stage:
        input: { id: stage, options: ["1-7", "CE-6"], default_index: 1 }
      medicine:
        if: { stage: "CE-6" }
        input: { id: medicine, default: 0 }
  - type: Mall
    if: { time_from: "16:00" }
    params: { shopping: true }

sessions:
  - account: "1234"
    set: { stage: "1-7" }
  - account: "5678"
    set: { stage: "CE-6", medicine: 3 }
  - account: "9012"
    tasks:
      - type: Recruit
        params: { select: [4, 5], confirm: [3, 4, 5] }
"#;

    /// A time of the official server. 2026-12-22 is a Tuesday.
    fn at(time: &str) -> Timestamp {
        let datetime: DateTime = format!("2026-12-22T{time}").parse().unwrap();
        tz::offset(8).to_timestamp(datetime).unwrap()
    }

    fn no_side_story(_: ClientType, _: Timestamp) -> Result<bool, BoxError> {
        panic!("side story data is not needed")
    }

    fn answers(answers: &[(&str, &str)]) -> BTreeMap<String, String> {
        answers
            .iter()
            .map(|(id, answer)| (id.to_string(), answer.to_string()))
            .collect()
    }

    struct Run<'a> {
        yaml: &'a str,
        context: TaskContext,
        now: Timestamp,
        answers: BTreeMap<String, String>,
    }

    impl<'a> Run<'a> {
        fn new(yaml: &'a str) -> Self {
            Self {
                yaml,
                context: TaskContext::default(),
                now: at("17:00:00"),
                answers: BTreeMap::new(),
            }
        }

        fn at(mut self, time: &str) -> Self {
            self.now = at(time);
            self
        }

        fn account(mut self, account: &str) -> Self {
            self.context.account = Some(account.to_owned());
            self
        }

        fn client_type(mut self, client_type: ClientType) -> Self {
            self.context.client_type = client_type;
            self
        }

        fn answers(mut self, values: &[(&str, &str)]) -> Self {
            self.answers = answers(values);
            self
        }

        fn with(&self, resolver: &mut Resolver<'_>) -> Result<Evaluated, EvaluateError> {
            let file: TaskFile = yaml_serde::from_str(self.yaml).unwrap();
            file.evaluate(
                &self.context,
                self.now,
                &self.answers,
                resolver,
                no_side_story,
            )
        }

        fn batch(&self) -> Evaluated {
            self.with(&mut Resolver::batch()).unwrap()
        }

        /// The error and its sources.
        #[track_caller]
        fn error(&self) -> String {
            let error = self.with(&mut Resolver::batch()).unwrap_err();
            let mut text = error.to_string();
            let mut source = std::error::Error::source(&error);
            while let Some(error) = source {
                text = format!("{text}: {error}");
                source = error.source();
            }
            text
        }

        fn prompt(&self, input: &str) -> (Evaluated, String) {
            let mut output = Vec::new();
            let evaluated = self
                .with(&mut Resolver::io(&mut input.as_bytes(), &mut output))
                .unwrap();
            (evaluated, String::from_utf8(output).unwrap())
        }
    }

    fn login(account: &str) -> Value {
        json!({
            "task_type": "StartUp",
            "params": {
                "start_game_enabled": true,
                "client_type": "Official",
                "account_name": account,
            },
        })
    }

    fn fight(params: Value) -> Value {
        let mut params = params;
        params["client_type"] = "Official".into();
        params["server"] = "CN".into();
        json!({ "task_type": "Fight", "params": params })
    }

    fn mall() -> Value {
        json!({ "task_type": "Mall", "params": { "shopping": true } })
    }

    fn recruit() -> Value {
        json!({
            "task_type": "Recruit",
            "params": { "select": [4, 5], "confirm": [3, 4, 5], "server": "CN" },
        })
    }

    #[track_caller]
    fn assert_sessions(evaluated: &Evaluated, expected: Value) {
        assert_eq!(serde_json::to_value(&evaluated.sessions).unwrap(), expected);
    }

    /// The parameters of all tasks written in the file.
    fn params(evaluated: &Evaluated) -> Vec<Value> {
        let tasks = evaluated.sessions.iter().flat_map(|session| &session.tasks);
        tasks.map(|task| task.params.clone().into()).collect()
    }

    fn outcomes(evaluated: &Evaluated) -> Vec<&TaskOutcome> {
        let tasks = evaluated.accounts.iter().flat_map(|account| &account.tasks);
        tasks.map(|task| &task.outcome).collect()
    }

    /// The parameters of a single Fight task on Tuesday, without those of the profile.
    fn fight_params(task: &str) -> Value {
        let yaml = format!("{{ version: 2, tasks: [{{ type: Fight, {task} }}] }}");
        let mut params = params(&Run::new(&yaml).batch()).remove(0);
        let map = params.as_object_mut().unwrap();
        map.retain(|name, _| name != "client_type" && name != "server");
        params
    }

    #[test]
    fn daily_in_the_evening() {
        let evaluated = Run::new(DAILY).at("17:00:00").batch();
        assert_sessions(
            &evaluated,
            json!([
                {
                    "name": "1**4",
                    "setup": login("1234"),
                    "tasks": [fight(json!({ "stage": "1-7" })), mall()],
                },
                {
                    "name": "5**8",
                    "setup": login("5678"),
                    "tasks": [fight(json!({ "stage": "CE-6", "medicine": 3 })), mall()],
                },
                { "name": "9**2", "setup": login("9012"), "tasks": [recruit()] },
            ]),
        );
        assert!(evaluated.close_game);
        assert_eq!(evaluated.warnings, []);
    }

    #[test]
    fn daily_before_the_shop_opens() {
        let evaluated = Run::new(DAILY).at("15:55:00").batch();
        assert_sessions(
            &evaluated,
            json!([
                {
                    "name": "1**4",
                    "setup": login("1234"),
                    "tasks": [fight(json!({ "stage": "1-7" }))],
                },
                {
                    "name": "5**8",
                    "setup": login("5678"),
                    "tasks": [fight(json!({ "stage": "CE-6", "medicine": 3 }))],
                },
                { "name": "9**2", "setup": login("9012"), "tasks": [recruit()] },
            ]),
        );
        assert!(evaluated.close_game);

        let account = &evaluated.accounts[1];
        assert_eq!(account.account.as_deref(), Some("5**8"));
        assert_eq!(account.tasks[0].outcome, TaskOutcome::Planned {
            position: TaskPosition::Task {
                session: 1,
                index: 0
            },
            overrides: vec![],
            answers: vec![
                Answer {
                    id: Some("stage".to_owned()),
                    description: Some("stage".to_owned()),
                    source: AnswerSource::Session,
                },
                Answer {
                    id: Some("medicine".to_owned()),
                    description: Some("medicine".to_owned()),
                    source: AnswerSource::Session,
                },
            ],
        });
        assert_eq!(
            account.tasks[1].outcome,
            TaskOutcome::Skipped(SkipReason::ConditionNotMet)
        );
        let condition = account.tasks[1].condition.as_ref().unwrap();
        assert_eq!(condition.to_string(), "time_from: \"16:00:00\"");
    }

    #[test]
    fn answers_of_the_command_line_apply_to_every_session() {
        let evaluated = Run::new(DAILY).answers(&[("stage", "1-7")]).batch();
        assert_sessions(
            &evaluated,
            json!([
                {
                    "name": "1**4",
                    "setup": login("1234"),
                    "tasks": [fight(json!({ "stage": "1-7" })), mall()],
                },
                {
                    "name": "5**8",
                    "setup": login("5678"),
                    "tasks": [fight(json!({ "stage": "1-7" })), mall()],
                },
                { "name": "9**2", "setup": login("9012"), "tasks": [recruit()] },
            ]),
        );
        assert_eq!(evaluated.warnings, [Warning::UnusedAnswer {
            session: Some(1),
            id: "medicine".to_owned(),
        }]);
        assert_eq!(
            evaluated.warnings[0].to_string(),
            "the answer to `medicine` in `sessions[1].set` is not used"
        );
        let TaskOutcome::Planned { answers, .. } = outcomes(&evaluated)[0] else {
            panic!("the first task is planned");
        };
        assert_eq!(answers[0].source, AnswerSource::CommandLine);
    }

    const TWO_ACCOUNTS: &str = r#"
version: 2
tasks:
  - type: Fight
    params:
      stage: { input: { id: stage, default: "1-7" } }
      medicine: { input: { id: medicine, default: 0 } }
sessions:
  - account: main
    set: { medicine: 1 }
  - account: alt
"#;

    #[test]
    fn terminal_answers_are_not_reused_for_another_account() {
        let (evaluated, output) = Run::new(TWO_ACCOUNTS).prompt("CE-6\nLS-6\n2\n");
        let params = params(&evaluated);
        assert_eq!(params[0]["stage"], "CE-6");
        assert_eq!(params[0]["medicine"], 1);
        assert_eq!(params[1]["stage"], "LS-6");
        assert_eq!(params[1]["medicine"], 2);
        assert_eq!(
            output,
            "Account m**n\n\
             Please input stage [default: 1-7]: \
             Account a*t\n\
             Please input stage [default: 1-7]: \
             Please input medicine [default: 0]: "
        );

        let sources: Vec<Vec<_>> = outcomes(&evaluated)
            .into_iter()
            .map(|outcome| match outcome {
                TaskOutcome::Planned { answers, .. } => {
                    answers.iter().map(|answer| answer.source).collect()
                }
                TaskOutcome::Skipped(_) => vec![],
            })
            .collect();
        assert_eq!(sources, [
            [AnswerSource::Terminal, AnswerSource::Session],
            [AnswerSource::Terminal, AnswerSource::Terminal],
        ]);
    }

    #[test]
    fn missing_answers_use_the_default_in_batch_mode() {
        let evaluated = Run::new(TWO_ACCOUNTS).batch();
        let params = params(&evaluated);
        assert_eq!(params[0]["medicine"], 1);
        assert_eq!(params[1]["medicine"], 0);

        let required = "{ version: 2, tasks: [{ type: Fight, params: \
                        { medicine: { input: { id: medicine, type: int } } } }] }";
        assert_eq!(
            Run::new(required).error(),
            "`tasks[0]`: failed to resolve the parameters: Failed to get an input value: \
             No default answer for question `medicine`"
        );
    }

    #[test]
    fn command_line_answers_come_before_those_of_the_session() {
        let evaluated = Run::new(TWO_ACCOUNTS).answers(&[("medicine", "9")]).batch();
        assert!(
            params(&evaluated)
                .iter()
                .all(|params| params["medicine"] == 9)
        );
        assert_eq!(evaluated.warnings, []);
    }

    #[test]
    fn unknown_answers_are_errors() {
        assert_eq!(
            Run::new(DAILY).answers(&[("stages", "1-7")]).error(),
            "no input has the id `stages` answered in the command line"
        );
        // The third account has its own tasks without questions.
        let yaml = DAILY.replace(
            "account: \"9012\"",
            "account: \"9012\"\n    set: { stage: 1-7 }",
        );
        assert_eq!(
            Run::new(&yaml).error(),
            "no input has the id `stage` answered in `sessions[2].set`"
        );
    }

    #[test]
    fn answers_to_unreached_questions_are_warnings() {
        let yaml = r#"
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    overrides:
      - if: { weekdays: [Mon] }
        params: { stage: { input: { id: monday, default: AP-5 } } }
  - type: Mall
  - type: Fight
    if: { weekdays: [Mon] }
    params: { medicine: { input: { id: medicine, default: 1 } } }
"#;
        let evaluated = Run::new(yaml)
            .answers(&[("medicine", "2"), ("monday", "CE-6")])
            .batch();
        assert_eq!(params(&evaluated)[0]["stage"], "1-7");
        let warnings: Vec<_> = evaluated.warnings.iter().map(Warning::to_string).collect();
        assert_eq!(warnings, [
            "the answer to `medicine` in the command line is not used",
            "the answer to `monday` in the command line is not used",
        ]);
    }

    #[test]
    fn nothing_is_returned_if_the_last_session_fails() {
        let yaml = DAILY.replace("medicine: 3", "medicine: many");
        assert_eq!(
            Run::new(&yaml).error(),
            "`tasks[0]` for `sessions[1]`: failed to resolve the parameters: \
             Failed to get an input value: Invalid answer for question `medicine`: \
             Invalid value `many`: expected a JSON integer"
        );
    }

    #[test]
    fn first_override_wins_by_default() {
        let overrides = "overrides: [\
             { if: { weekdays: [Mon] }, params: { stage: a } }, \
             { if: { weekdays: [Tue] }, params: { stage: b, stone: 1 } }, \
             { if: { weekdays: [Tue] }, params: { stage: c, times: 1 } }]";
        let base = "params: { stage: x, medicine: 1 }";
        assert_eq!(
            fight_params(&format!("{base}, {overrides}")),
            json!({ "stage": "b", "medicine": 1, "stone": 1 })
        );
        assert_eq!(
            fight_params(&format!("{base}, override_strategy: merge, {overrides}")),
            json!({ "stage": "c", "medicine": 1, "stone": 1, "times": 1 })
        );
    }

    #[test]
    fn task_runs_with_its_own_parameters_if_no_override_applies() {
        for strategy in ["first", "merge"] {
            assert_eq!(
                fight_params(&format!(
                    "params: {{ stage: x }}, override_strategy: {strategy}, \
                     overrides: [{{ if: {{ weekdays: [Mon] }}, params: {{ stage: a }} }}]"
                )),
                json!({ "stage": "x" })
            );
        }
    }

    #[test]
    fn overrides_merge_plain_objects_and_replace_everything_else() {
        let overridden = |base: &str, params: &str| {
            fight_params(&format!(
                "params: {base}, overrides: [{{ if: {{ weekdays: [Tue] }}, params: {params} }}]"
            ))
        };
        assert_eq!(
            overridden(
                "{ drops: { '1': 1, '2': 2 } }",
                "{ drops: { '2': 3, '3': 3 } }"
            ),
            json!({ "drops": { "1": 1, "2": 3, "3": 3 } })
        );
        assert_eq!(
            overridden(
                "{ stage: { input: { default: a } }, medicine: { if: { stage: a }, value: 1 } }",
                "{ stage: b }"
            ),
            json!({ "stage": "b" })
        );
        assert_eq!(
            overridden(
                "{ stage: b, medicine: 1 }",
                "{ medicine: { if: { stage: a }, value: 2 } }"
            ),
            json!({ "stage": "b" })
        );
    }

    #[test]
    fn applied_overrides_are_reported() {
        let yaml = r#"
version: 2
tasks:
  - type: Fight
    override_strategy: merge
    overrides:
      - { if: { weekdays: [Tue] }, params: { stage: a } }
      - { if: { weekdays: [Mon] }, params: { stage: b } }
      - { if: { weekdays: [Tue] }, params: { stage: c } }
"#;
        let evaluated = Run::new(yaml).batch();
        assert!(matches!(
            outcomes(&evaluated)[..],
            [TaskOutcome::Planned { overrides, .. }] if *overrides == [0, 2]
        ));
    }

    #[test]
    fn side_story_is_checked_once_at_the_time_of_the_run() {
        let yaml = r#"
version: 2
tasks:
  - type: Fight
    params: { stage: "1-7" }
    overrides: [{ if: { on_side_story: true }, params: { stage: "" } }]
  - type: Mall
    if: { not: { on_side_story: true } }
"#;
        let file: TaskFile = yaml_serde::from_str(yaml).unwrap();
        let context = TaskContext {
            client_type: ClientType::YoStarKR,
            ..TaskContext::default()
        };
        let mut calls = Vec::new();
        let evaluated = file
            .evaluate(
                &context,
                at("17:00:00"),
                &BTreeMap::new(),
                &mut Resolver::batch(),
                |client_type, now| {
                    calls.push((client_type, now));
                    Ok(true)
                },
            )
            .unwrap();
        assert_eq!(calls, [(ClientType::YoStarKR, at("17:00:00"))]);
        assert_eq!(evaluated.sessions[0].tasks.len(), 1);
        assert_eq!(params(&evaluated)[0]["stage"], "");

        let error = file
            .evaluate(
                &context,
                at("17:00:00"),
                &BTreeMap::new(),
                &mut Resolver::batch(),
                |_, _| Err("no such file".into()),
            )
            .unwrap_err();
        assert_eq!(error.to_string(), "failed to check for an open side story");
    }

    #[test]
    fn accounts_without_tasks_are_left_out() {
        let yaml = r#"
version: 2
tasks: [{ type: Mall, if: { time_from: "16:00" } }]
sessions:
  - account: main
  - { account: alt, tasks: [{ type: Award }] }
"#;
        let evaluated = Run::new(yaml).at("15:55:00").batch();
        assert_eq!(evaluated.sessions.len(), 1);
        assert_eq!(evaluated.sessions[0].name.as_deref(), Some("a*t"));
        assert_eq!(evaluated.accounts.len(), 2);
        assert_eq!(
            evaluated.accounts[0].tasks[0].outcome,
            TaskOutcome::Skipped(SkipReason::ConditionNotMet)
        );
        assert!(matches!(
            evaluated.accounts[1].tasks[0].outcome,
            TaskOutcome::Planned {
                position: TaskPosition::Task {
                    session: 0,
                    index: 0
                },
                ..
            }
        ));
    }

    #[test]
    fn nothing_to_do_without_any_task() {
        let yaml = "{ version: 2, close_game: true, tasks: \
                    [{ type: Mall, if: { weekdays: [Mon] } }, \
                     { type: Fight, params: { enable: false } }] }";
        let evaluated = Run::new(yaml).account("main").batch();
        assert_eq!(evaluated.sessions, []);
        assert_eq!(evaluated.warnings, []);
        assert_eq!(outcomes(&evaluated), [
            &TaskOutcome::Skipped(SkipReason::ConditionNotMet),
            &TaskOutcome::Skipped(SkipReason::Disabled),
        ]);
    }

    #[test]
    fn default_account_is_logged_in_if_there_is_one() {
        let yaml =
            "{ version: 2, tasks: [{ type: Mall, name: shop, params: { shopping: true } }] }";
        let task = json!({ "name": "shop", "task_type": "Mall", "params": { "shopping": true } });
        assert_sessions(
            &Run::new(yaml).account("1234").batch(),
            json!([{ "name": "1**4", "setup": login("1234"), "tasks": [task] }]),
        );
        assert_sessions(
            &Run::new(yaml).batch(),
            json!([{
                "setup": {
                    "task_type": "StartUp",
                    "params": { "start_game_enabled": true, "client_type": "Official" },
                },
                "tasks": [task],
            }]),
        );
    }

    const OWN_STARTUP: &str = r#"
version: 2
start_game: false
tasks:
  - type: StartUp
    params: { start_game_enabled: true }
  - type: Mall
  - type: CloseDown
  - type: StartUp
    name: again
    params: { start_game_enabled: true }
  - type: Award
  - type: StartUp
"#;

    #[test]
    fn own_startup_starts_a_new_session() {
        let own_login = |name: Option<&str>, params: Value| {
            let mut task = json!({ "task_type": "StartUp", "params": params });
            task["params"]["client_type"] = "Official".into();
            task["params"]["account_name"] = "1234".into();
            if let Some(name) = name {
                task["name"] = name.into();
            }
            task
        };
        let start = json!({ "start_game_enabled": true });
        let expected = json!([
            {
                "name": "1**4",
                "setup": own_login(None, start.clone()),
                "tasks": [
                    { "task_type": "Mall", "params": {} },
                    { "task_type": "CloseDown", "params": { "client_type": "Official" } },
                ],
            },
            {
                "name": "1**4",
                "setup": own_login(Some("again"), start),
                "tasks": [{ "task_type": "Award", "params": {} }],
            },
            { "name": "1**4", "setup": own_login(None, json!({})), "tasks": [] },
        ]);

        let evaluated = Run::new(OWN_STARTUP).account("1234").batch();
        assert_sessions(&evaluated, expected.clone());
        let positions: Vec<_> = outcomes(&evaluated)
            .into_iter()
            .map(|outcome| match outcome {
                TaskOutcome::Planned { position, .. } => *position,
                TaskOutcome::Skipped(_) => panic!("no task is skipped"),
            })
            .collect();
        assert_eq!(positions, [
            TaskPosition::Setup { session: 0 },
            TaskPosition::Task {
                session: 0,
                index: 0
            },
            TaskPosition::Task {
                session: 0,
                index: 1
            },
            TaskPosition::Setup { session: 1 },
            TaskPosition::Task {
                session: 1,
                index: 0
            },
            TaskPosition::Setup { session: 2 },
        ]);

        // The account of the session is used in the same way.
        let sessions = format!("{OWN_STARTUP}\nsessions: [{{ account: '1234' }}]");
        assert_sessions(&Run::new(&sessions).batch(), expected);
    }

    #[test]
    fn tasks_before_an_own_startup_run_with_the_current_account() {
        let yaml = "{ version: 2, start_game: false, tasks: \
                    [{ type: Mall }, { type: StartUp }, { type: Award }] }";
        let evaluated = Run::new(yaml).account("1234").batch();
        let sessions = &evaluated.sessions;
        assert_eq!(sessions.len(), 2);
        assert_eq!((&sessions[0].name, &sessions[0].setup), (&None, &None));
        assert_eq!(sessions[1].name.as_deref(), Some("1**4"));
        assert_eq!(evaluated.warnings, []);
    }

    #[test]
    fn unused_default_account_is_a_warning() {
        let yaml = "{ version: 2, start_game: false, tasks: [{ type: Mall }] }";
        let evaluated = Run::new(yaml).account("1234").batch();
        assert_eq!(evaluated.sessions[0].name, None);
        assert_eq!(evaluated.warnings, [Warning::AccountNotSwitched]);
        assert_eq!(Run::new(yaml).batch().warnings, []);
    }

    #[test]
    fn sessions_must_begin_with_an_enabled_startup() {
        for (tasks, expected) in [
            ("[{ type: Mall }, { type: StartUp }]", "`tasks[0]`"),
            (
                "[{ type: StartUp, if: { weekdays: [Mon] } }, { type: Mall }]",
                "`tasks[1]`",
            ),
            (
                "[{ type: StartUp, params: { enable: false } }, { type: Mall }]",
                "`tasks[1]`",
            ),
        ] {
            let yaml = format!(
                "{{ version: 2, start_game: false, tasks: {tasks}, sessions: [{{ account: a }}] }}"
            );
            assert_eq!(
                Run::new(&yaml).error(),
                format!(
                    "{expected} for `sessions[0]`: the first task of a session must be a StartUp \
                     task if `start_game` is false"
                )
            );
        }

        // Nothing to do, so there is no need to log in.
        let skipped = "{ version: 2, start_game: false, \
                       tasks: [{ type: Mall, if: { weekdays: [Mon] } }], sessions: [{ account: a }] }";
        assert_eq!(Run::new(skipped).batch().sessions, []);
    }

    #[test]
    fn accounts_need_a_client_that_can_switch() {
        use ClientType::*;
        let without_account = "{ version: 2, tasks: [{ type: Mall }] }";
        for client_type in [YoStarEN, YoStarJP] {
            let expected = format!("{client_type} does not support switching accounts");
            assert_eq!(Run::new(DAILY).client_type(client_type).error(), expected);
            assert_eq!(
                Run::new(without_account)
                    .account("a")
                    .client_type(client_type)
                    .error(),
                expected
            );
            let run = Run::new(without_account).client_type(client_type);
            assert_eq!(run.batch().sessions.len(), 1);
        }
        for client_type in [Official, Bilibili, Txwy, YoStarKR] {
            let run = Run::new(DAILY).client_type(client_type);
            assert_eq!(run.batch().sessions.len(), 3);
        }
    }

    #[test]
    fn fight_parameters_are_checked_after_they_are_resolved() {
        let yaml = r#"
version: 2
tasks:
  - type: Fight
    params: { medicine: { input: { id: medicine, default: "1" } }, medicines: 1 }
sessions:
  - account: a
  - account: b
"#;
        assert_eq!(
            Run::new(yaml).error(),
            "`tasks[0]` for `sessions[0]`: `medicine` must be a 32-bit integer"
        );
        let yaml = yaml.replace("\"1\"", "1");
        let evaluated = Run::new(&yaml).batch();
        assert_eq!(params(&evaluated)[0]["medicines"], 1);
        let warnings: Vec<_> = evaluated.warnings.iter().map(Warning::to_string).collect();
        assert_eq!(warnings, [
            "`tasks[0]`: unknown parameter `medicines` of Fight"
        ]);
    }

    #[test]
    fn relative_filenames_refer_to_the_config_directory() {
        let absolute = maa_dirs::config().join("infrast").join("plan.json");
        for filename in ["plan.json".as_ref(), absolute.as_path()] {
            let yaml = json!({
                "version": 2,
                "tasks": [{ "type": "Infrast", "params": { "filename": filename } }],
            });
            let evaluated = Run::new(&yaml.to_string()).batch();
            assert_eq!(params(&evaluated)[0]["filename"], json!(absolute));
        }
    }

    #[test]
    fn previous_questions_of_the_resolver_are_ignored() {
        let mut resolver = Resolver::batch();
        maa_question::Confirm::new()
            .with_id("other")
            .with_default(true)
            .resolve(&mut resolver)
            .unwrap();
        let evaluated = Run::new("{ version: 2, tasks: [{ type: Mall }] }")
            .with(&mut resolver)
            .unwrap();
        assert!(matches!(
            outcomes(&evaluated)[..],
            [TaskOutcome::Planned { answers, .. }] if answers.is_empty()
        ));
    }

    #[test]
    fn end_of_input_fails_the_evaluation() {
        let mut output = io::sink();
        let mut input = io::empty();
        let error = Run::new(TWO_ACCOUNTS)
            .with(&mut Resolver::io(&mut input, &mut output))
            .unwrap_err();
        assert!(matches!(error, EvaluateError::Params { .. }));
    }

    #[test]
    fn masked_text_keeps_at_most_two_characters() {
        for (secret, masked) in [
            ("", ""),
            ("张", "*"),
            ("张三", "**"),
            ("张三丰", "张*丰"),
            ("1234", "1**4"),
        ] {
            assert_eq!(mask(secret), masked);
        }
    }
}
