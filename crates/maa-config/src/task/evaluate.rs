use std::{collections::BTreeMap, fmt, path::Path};

use jiff::{Timestamp, tz};
use maa_question::Resolver;
use maa_run_types::{Login, SessionPlan, TaskPlan};
use maa_str_ext::ToUtf8String;
use maa_task_params::{ParamsTemplate, ParseError, TaskParams};
use maa_types::{ClientType, TaskType};
use serde_json::Value;

use super::{Condition, OverrideStrategy, Task, TaskFile, condition::Clock, input_ids};
use crate::TaskContext;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Everything that decides what a task file does in a run, apart from the answers to questions that
/// have to be asked.
pub struct EvaluateArgs<'a> {
    /// The settings of the profile.
    pub context: &'a TaskContext,
    /// The time at which all conditions are decided.
    pub now: Timestamp,
    /// Returns whether a side story is open for the client at that time. It is only called if a
    /// condition depends on it.
    pub is_side_story_open: &'a dyn Fn() -> Result<bool, BoxError>,
    /// The answers of the command line, by the id of the input. They take precedence over `set` of
    /// a session.
    pub answers: &'a BTreeMap<String, String>,
    /// The directory for relative paths of files, which are looked up in a subdirectory with the
    /// name of the task type.
    pub config_dir: &'a Path,
}

/// The tasks of an account in a run.
#[derive(Clone, Debug, PartialEq)]
pub struct AccountTasks {
    /// The configured account, or `None` for the one that is logged in.
    pub account: Option<String>,
    /// The login before the tasks, or `None` if `start_game` is not set or all tasks are skipped.
    pub login: Option<Login>,
    /// The tasks in the order of the file, including skipped ones.
    pub tasks: Vec<EvaluatedTask>,
}

impl AccountTasks {
    /// Returns whether the answer to the input that has this id decides if a task is executed, or
    /// is a parameter of a task that is executed.
    pub fn uses_answer(&self, id: &str) -> bool {
        self.tasks.iter().any(|task| match &task.outcome {
            TaskOutcome::Planned { answers, .. } => answers
                .iter()
                .any(|answer| answer.id.as_deref() == Some(id)),
            TaskOutcome::Skipped(SkipReason::Disabled(answer)) => answer
                .as_ref()
                .is_some_and(|answer| answer.id.as_deref() == Some(id)),
            TaskOutcome::Skipped(SkipReason::Condition(_)) => false,
        })
    }
}

/// A task whose conditions are decided and whose questions are answered.
#[derive(Clone, Debug, PartialEq)]
pub struct EvaluatedTask {
    /// The name to display.
    pub name: Option<String>,
    /// The type of the task.
    pub kind: TaskType,
    /// Whether and how the task is executed.
    pub outcome: TaskOutcome,
}

impl EvaluatedTask {
    /// Returns the task to execute, or `None` if it is skipped.
    fn plan(&self) -> Option<TaskPlan> {
        let TaskOutcome::Planned { params, .. } = &self.outcome else {
            return None;
        };
        Some(TaskPlan {
            name: self.name.clone(),
            params: params.clone(),
        })
    }
}

/// Whether and how a task is executed.
#[derive(Clone, Debug, PartialEq)]
pub enum TaskOutcome {
    /// The task is not executed.
    Skipped(SkipReason),
    /// The task is executed.
    Planned {
        /// The final parameters.
        params: TaskParams,
        /// The indices of the overrides that apply.
        overrides: Vec<usize>,
        /// The parameters that come from an input.
        answers: Vec<Answer>,
    },
}

/// The reason for skipping a task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// The condition of the task is not met.
    Condition(Condition),
    /// The parameter `enable` is `false`, which is the given answer if it comes from an input.
    Disabled(Option<Answer>),
}

/// Where the value of a parameter comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The name of the parameter.
    pub param: String,
    /// The id of the input, if it has any.
    pub id: Option<String>,
    /// The source of the value.
    pub source: AnswerSource,
}

/// The source of an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnswerSource {
    /// The answers of the command line.
    CommandLine,
    /// `set` of the session.
    Session,
    /// The resolver, which asks on the terminal or uses the default.
    Resolver,
}

/// An error that prevents a valid task file from being executed.
#[derive(Debug, thiserror::Error)]
pub enum EvaluateError {
    #[error("client type `{0}` does not support switching accounts, remove `sessions`")]
    AccountNotSupported(ClientType),
    #[error("no input has the id `{0}`")]
    UnknownAnswer(String),
    #[error("{task}: `overrides[{index}]` does not fit the overrides applied before it")]
    Override {
        task: TaskLocation,
        index: usize,
        source: ParseError,
    },
    #[error("{task}: failed to get an input")]
    Input {
        task: TaskLocation,
        source: maa_question::Error,
    },
    #[error("{task}: invalid parameters")]
    Params {
        task: TaskLocation,
        source: serde_json::Error,
    },
    #[error("{task}: the path of a file is not valid UTF-8")]
    Filename {
        task: TaskLocation,
        source: maa_str_ext::Error,
    },
    #[error("failed to check for an open side story")]
    SideStory(#[source] BoxError),
}

/// The position of a task in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskLocation {
    /// The index of the session that executes the task, if the file has any.
    pub session: Option<usize>,
    /// The index of the task in the list of the session.
    pub index: usize,
}

impl fmt::Display for TaskLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`tasks[{}]`", self.index)?;
        match self.session {
            Some(session) => write!(f, " of `sessions[{session}]`"),
            None => Ok(()),
        }
    }
}

impl TaskFile {
    /// Decides all conditions and gets all inputs, separately for each account.
    ///
    /// Inputs without an answer in `args` or in the file are left to the resolver, whose own
    /// presets are replaced.
    ///
    /// # Errors
    ///
    /// Returns an error if a task of any account cannot be executed, so that nothing is executed
    /// for the other accounts either.
    pub fn evaluate(
        &self,
        args: &EvaluateArgs<'_>,
        resolver: &mut Resolver<'_>,
    ) -> Result<Vec<AccountTasks>, EvaluateError> {
        let lists = self
            .sessions
            .iter()
            .filter_map(|session| session.tasks.as_deref());
        let ids: Vec<_> = lists.chain([&*self.tasks]).map(input_ids).collect();
        let is_unknown = |id: &&String| !ids.iter().any(|ids| ids.contains(id.as_str()));
        if let Some(id) = args.answers.keys().find(is_unknown) {
            return Err(EvaluateError::UnknownAnswer(id.clone()));
        }

        let evaluation = Evaluation {
            args,
            clock: Clock {
                now: args.now,
                client_type: args.context.client_type,
                local: tz::TimeZone::system(),
            },
            start_game: self.start_game,
        };
        if self.sessions.is_empty() {
            let context = TaskContext {
                // Without a login, the tasks use the account that is logged in.
                account: args.context.account.clone().filter(|_| self.start_game),
                ..args.context.clone()
            };
            let set = BTreeMap::new();
            let account = evaluation.account(None, &context, &set, &self.tasks, resolver)?;
            return Ok(vec![account]);
        }
        if !args.context.client_type.can_switch_account() {
            return Err(EvaluateError::AccountNotSupported(args.context.client_type));
        }
        self.sessions
            .iter()
            .enumerate()
            .map(|(i, session)| {
                let context = TaskContext {
                    account: Some(session.account.clone()),
                    ..args.context.clone()
                };
                let tasks = session.tasks.as_ref().unwrap_or(&self.tasks);
                evaluation.account(Some(i), &context, &session.set, tasks, resolver)
            })
            .collect()
    }
}

/// Returns the sessions of a [`RunPlan`](maa_run_types::RunPlan), which are empty if all tasks are
/// skipped.
pub fn sessions(accounts: &[AccountTasks]) -> Vec<SessionPlan> {
    let sessions = accounts.iter().map(|account| SessionPlan {
        name: account.account.clone(),
        login: account.login.clone(),
        tasks: account
            .tasks
            .iter()
            .filter_map(EvaluatedTask::plan)
            .collect(),
    });
    sessions
        .filter(|session| session.login.is_some() || !session.tasks.is_empty())
        .collect()
}

struct Evaluation<'a> {
    args: &'a EvaluateArgs<'a>,
    clock: Clock,
    start_game: bool,
}

impl Evaluation<'_> {
    fn account(
        &self,
        session: Option<usize>,
        context: &TaskContext,
        set: &BTreeMap<String, String>,
        tasks: &[Task],
        resolver: &mut Resolver<'_>,
    ) -> Result<AccountTasks, EvaluateError> {
        let heading = context.account.as_ref().filter(|_| session.is_some());
        let presets = set.iter().chain(self.args.answers);
        resolver.start_group(
            heading.map(|account| format!("Account {account}")),
            presets
                .map(|(id, answer)| (id.clone(), answer.clone()))
                .collect(),
        );

        let mut evaluated = Vec::new();
        for (index, task) in tasks.iter().enumerate() {
            let location = TaskLocation { session, index };
            evaluated.push(EvaluatedTask {
                name: task.name.clone(),
                kind: task.kind,
                outcome: self.task(location, context, set, task, resolver)?,
            });
        }
        let is_planned = |task: &EvaluatedTask| matches!(task.outcome, TaskOutcome::Planned { .. });
        let logs_in = self.start_game && evaluated.iter().any(is_planned);
        Ok(AccountTasks {
            account: context.account.clone(),
            login: logs_in.then(|| Login {
                account: context.account.clone(),
            }),
            tasks: evaluated,
        })
    }

    fn task(
        &self,
        location: TaskLocation,
        context: &TaskContext,
        set: &BTreeMap<String, String>,
        task: &Task,
        resolver: &mut Resolver<'_>,
    ) -> Result<TaskOutcome, EvaluateError> {
        if let Some(condition) = &task.condition
            && !self.is_met(condition)?
        {
            return Ok(TaskOutcome::Skipped(SkipReason::Condition(
                condition.clone(),
            )));
        }

        let (mut template, overrides) = self.apply_overrides(location, task)?;
        template.sort_inputs(task.kind);
        let mut answers = template
            .inputs()
            .map(|(name, input)| Answer {
                param: name.to_owned(),
                id: input.id().map(str::to_owned),
                source: match input.id() {
                    Some(id) if self.args.answers.contains_key(id) => AnswerSource::CommandLine,
                    Some(id) if set.contains_key(id) => AnswerSource::Session,
                    _ => AnswerSource::Resolver,
                },
            })
            .collect::<Vec<_>>();
        let input_error = |source| EvaluateError::Input {
            task: location,
            source,
        };
        // The other inputs do not matter if the task is not executed.
        template
            .resolve_input("enable", resolver)
            .map_err(input_error)?;
        if template.params().get("enable") == Some(&Value::Bool(false)) {
            answers.retain(|answer| answer.param == "enable");
            return Ok(TaskOutcome::Skipped(SkipReason::Disabled(answers.pop())));
        }
        let mut params = template.resolve(resolver).map_err(input_error)?;
        if let Some(Value::String(filename)) = params.get_mut("filename") {
            // An absolute path replaces the directory.
            let dir = self.args.config_dir.join(task.kind.to_str().to_lowercase());
            let path = dir.join(&*filename).to_utf8_string();
            *filename = path.map_err(|source| EvaluateError::Filename {
                task: location,
                source,
            })?;
        }
        let mut params =
            TaskParams::from_params(task.kind, params).map_err(|source| EvaluateError::Params {
                task: location,
                source,
            })?;
        context.fill(&mut params);
        Ok(TaskOutcome::Planned {
            params,
            overrides,
            answers,
        })
    }

    /// Returns the parameters of a task and the indices of the overrides that are applied to them.
    fn apply_overrides(
        &self,
        location: TaskLocation,
        task: &Task,
    ) -> Result<(ParamsTemplate, Vec<usize>), EvaluateError> {
        let mut template = task.params.clone();
        let mut applied = Vec::new();
        for (index, item) in task.overrides.iter().enumerate() {
            if !self.is_met(&item.condition)? {
                continue;
            }
            template =
                template
                    .with_layer(&item.params)
                    .map_err(|source| EvaluateError::Override {
                        task: location,
                        index,
                        source,
                    })?;
            applied.push(index);
            if task.override_strategy == OverrideStrategy::First {
                break;
            }
        }
        Ok((template, applied))
    }

    fn is_met(&self, condition: &Condition) -> Result<bool, EvaluateError> {
        condition
            .is_met(&self.clock, &mut || (self.args.is_side_story_open)())
            .map_err(EvaluateError::SideStory)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::cell::Cell;

    use jiff::civil::DateTime;
    use serde_json::json;

    use super::*;

    const DAILY: &str = r#"
version: 2
tasks:
  - type: Fight
    inputs:
      stage: { id: stage, options: ["1-7", "CE-6"], default_index: 1 }
      medicine: { id: medicine, default: 0 }
  - type: Mall
    if: { time_from: "16:00", timezone: Game }
    params: { shopping: true }
sessions:
  - account: "1234"
  - account: "5678"
    set: { stage: "CE-6", medicine: 3 }
  - account: "9012"
    tasks: [{ type: Recruit, name: tags, params: { select: [4, 5] } }]
"#;

    struct Run {
        file: TaskFile,
        context: TaskContext,
        now: Timestamp,
        answers: BTreeMap<String, String>,
    }

    impl Run {
        /// Runs at 17:00 of the official server on a Tuesday.
        fn new(yaml: &str) -> Self {
            Self {
                file: yaml_serde::from_str(yaml).unwrap(),
                context: TaskContext::default(),
                now: at("2026-12-22T17:00:00"),
                answers: BTreeMap::new(),
            }
        }

        fn account(mut self, account: &str) -> Self {
            self.context.account = Some(account.to_owned());
            self
        }

        fn answer(mut self, id: &str, answer: &str) -> Self {
            self.answers.insert(id.to_owned(), answer.to_owned());
            self
        }

        fn with(&self, resolver: &mut Resolver<'_>) -> Result<Vec<AccountTasks>, EvaluateError> {
            let args = EvaluateArgs {
                context: &self.context,
                now: self.now,
                is_side_story_open: &|| panic!("side story data is not needed"),
                answers: &self.answers,
                config_dir: Path::new("/config"),
            };
            self.file.evaluate(&args, resolver)
        }

        fn batch(&self) -> Vec<AccountTasks> {
            self.with(&mut Resolver::batch()).unwrap()
        }

        fn error(&self) -> String {
            let error = self.with(&mut Resolver::batch()).unwrap_err();
            match std::error::Error::source(&error) {
                Some(source) => format!("{error}: {source}"),
                None => error.to_string(),
            }
        }
    }

    fn at(datetime: &str) -> Timestamp {
        let datetime: DateTime = datetime.parse().unwrap();
        tz::offset(8).to_timestamp(datetime).unwrap()
    }

    fn session(account: &str, tasks: Vec<TaskPlan>) -> SessionPlan {
        SessionPlan {
            name: Some(account.to_owned()),
            login: Some(Login {
                account: Some(account.to_owned()),
            }),
            tasks,
        }
    }

    fn task(kind: TaskType, params: Value) -> TaskPlan {
        let Value::Object(params) = params else {
            panic!("{params} is not an object");
        };
        TaskPlan {
            name: None,
            params: TaskParams::from_params(kind, params).unwrap(),
        }
    }

    fn fight(stage: &str, medicine: i32) -> TaskPlan {
        task(
            TaskType::Fight,
            json!({
                "stage": stage,
                "medicine": medicine,
                "client_type": "Official",
                "server": "CN",
            }),
        )
    }

    fn mall() -> TaskPlan {
        task(TaskType::Mall, json!({ "shopping": true }))
    }

    fn recruit() -> TaskPlan {
        TaskPlan {
            name: Some("tags".to_owned()),
            ..task(
                TaskType::Recruit,
                json!({ "select": [4, 5], "server": "CN" }),
            )
        }
    }

    /// Returns the final parameters of the only task, which is a `Fight` on a Tuesday.
    fn fight_params(fields: &str) -> Value {
        let yaml =
            format!("{{ version: 2, start_game: false, tasks: [{{ type: Fight, {fields} }}] }}");
        let [account] = &Run::new(&yaml).batch()[..] else {
            panic!("there is one account");
        };
        let TaskOutcome::Planned { params, .. } = &account.tasks[0].outcome else {
            panic!("the task is not skipped");
        };
        let mut params = json!(params.as_params());
        params
            .as_object_mut()
            .unwrap()
            .retain(|name, _| !["client_type", "server"].contains(&name.as_str()));
        params
    }

    #[test]
    fn accounts_share_tasks_but_not_answers() {
        assert_eq!(sessions(&Run::new(DAILY).batch()), [
            session("1234", vec![fight("1-7", 0), mall()]),
            session("5678", vec![fight("CE-6", 3), mall()]),
            session("9012", vec![recruit()]),
        ]);

        let run = Run {
            now: at("2026-12-22T15:55:00"),
            ..Run::new(DAILY).answer("stage", "1-7")
        };
        let accounts = run.batch();
        assert_eq!(sessions(&accounts), [
            session("1234", vec![fight("1-7", 0)]),
            session("5678", vec![fight("1-7", 3)]),
            session("9012", vec![recruit()]),
        ]);

        let [fight, mall] = &accounts[1].tasks[..] else {
            panic!("there are two tasks");
        };
        let TaskOutcome::Planned { answers, .. } = &fight.outcome else {
            panic!("the first task is not skipped");
        };
        let answers = answers.iter().map(|answer| (&*answer.param, answer.source));
        assert!(answers.eq([
            ("stage", AnswerSource::CommandLine),
            ("medicine", AnswerSource::Session),
        ]));
        let TaskOutcome::Skipped(SkipReason::Condition(condition)) = &mall.outcome else {
            panic!("the shop is not open yet");
        };
        assert_eq!(
            condition.to_string(),
            "time_from: \"16:00:00\", timezone: Game"
        );
    }

    #[test]
    fn questions_follow_parameter_order_after_overrides() {
        let run = Run::new(
            r#"
version: 2
tasks:
  - type: Fight
    inputs:
      z: { default: 3 }
      times: { default: 1 }
      a: { default: false }
      stage: { id: stage, options: [CE-5, CE-6], default_index: 2, allow_custom: true }
      enable: { default: true }
    overrides:
      - if: { weekdays: [Tue], timezone: Game }
        inputs:
          extra: { default: 2.5 }
          stage: { allow_custom: false }
          medicine: { default: 0 }
"#,
        );
        let accounts = run
            .with(&mut Resolver::io(
                &mut "y\n\n1\n2\ny\n3.5\n4\n".as_bytes(),
                &mut Vec::new(),
            ))
            .unwrap();
        let TaskOutcome::Planned {
            params, answers, ..
        } = &accounts[0].tasks[0].outcome
        else {
            panic!("the task is not skipped");
        };
        assert!(
            answers
                .iter()
                .map(|answer| answer.param.as_str())
                .eq(["enable", "stage", "medicine", "times", "a", "extra", "z"])
        );
        assert_eq!(
            json!(params.as_params()),
            json!({
                "enable": true, "stage": "CE-6", "medicine": 1, "times": 2,
                "a": true, "extra": 3.5, "z": 4, "client_type": "Official", "server": "CN"
            })
        );
        assert!(matches!(
            run.answer("stage", "1-7").with(&mut Resolver::batch()),
            Err(EvaluateError::Input {
                source: maa_question::Error::InvalidPreset { .. },
                ..
            })
        ));
    }

    #[test]
    fn questions_are_asked_for_each_account() {
        let yaml = r#"
version: 2
tasks:
  - type: Fight
    inputs: { stage: { id: stage, default: "1-7" }, medicine: { id: medicine, default: 0 } }
sessions: [{ account: main, set: { medicine: 1 } }, { account: alt }]
"#;
        let mut output = Vec::new();
        let accounts = Run::new(yaml)
            .with(&mut Resolver::io(
                &mut "CE-6\nLS-6\n2\n".as_bytes(),
                &mut output,
            ))
            .unwrap();
        let sessions = sessions(&accounts);
        assert_eq!(sessions[0].tasks, [fight("CE-6", 1)]);
        assert_eq!(sessions[1].tasks, [fight("LS-6", 2)]);
        assert_eq!(
            String::from_utf8(output).unwrap(),
            "Account main\n\
             Please input stage [default: 1-7]: \
             Account alt\n\
             Please input stage [default: 1-7]: \
             Please input medicine [default: 0]: "
        );
    }

    #[test]
    fn invalid_answers() {
        assert_eq!(
            Run::new(DAILY).answer("stages", "1-7").error(),
            "no input has the id `stages`"
        );
        assert_eq!(
            Run::new(&DAILY.replace("medicine: 3", "medicine: many")).error(),
            "`tasks[0]` of `sessions[1]`: failed to get an input: Invalid answer for question \
             `medicine`: Invalid value `many`: invalid digit found in string"
        );
        let yaml = "{ version: 2, tasks: [{ type: Fight, inputs: { times: { type: int } } }] }";
        assert_eq!(
            Run::new(yaml).error(),
            "`tasks[0]`: failed to get an input: No default answer for question `times`"
        );
    }

    #[test]
    fn overrides_apply_in_order() {
        const OVERRIDES: &str = "params: { stage: x, drops: { a: 1 } }, overrides: [\
             { if: { weekdays: [Mon], timezone: Game }, params: { stage: a } }, \
             { if: { weekdays: [Tue], timezone: Game }, params: { stage: b, drops: { b: 2 } } }, \
             { if: { weekdays: [Tue], timezone: Game }, params: { stage: c, times: 1 } }]";
        assert_eq!(
            fight_params(OVERRIDES),
            json!({ "stage": "b", "drops": { "a": 1, "b": 2 } })
        );
        assert_eq!(
            fight_params(&format!("{OVERRIDES}, override_strategy: merge")),
            json!({ "stage": "c", "drops": { "a": 1, "b": 2 }, "times": 1 })
        );
        assert_eq!(
            fight_params(
                "params: { stage: x }, overrides: \
                 [{ if: { weekdays: [Mon], timezone: Game }, params: { stage: a } }]"
            ),
            json!({ "stage": "x" })
        );
    }

    #[test]
    fn overrides_fix_inputs_or_change_their_default() {
        let yaml = r#"
version: 2
tasks:
  - type: Fight
    inputs: { stage: { id: stage, type: string }, medicine: { id: medicine, default: 0 } }
    overrides:
      - if: { weekdays: [Tue], timezone: Game }
        params: { stage: AP-5 }
        inputs: { medicine: { default: 5 } }
"#;
        let run = Run::new(yaml).answer("stage", "CE-6");
        assert_eq!(sessions(&run.batch())[0].tasks, [fight("AP-5", 5)]);
        let run = run.answer("medicine", "1");
        let accounts = run.batch();
        assert_eq!(sessions(&accounts)[0].tasks, [fight("AP-5", 1)]);
        assert!(accounts[0].uses_answer("medicine"));
        assert!(!accounts[0].uses_answer("stage"));
    }

    #[test]
    fn overrides_that_apply_together_must_fit() {
        let yaml = r#"
version: 2
tasks:
  - type: Fight
    inputs: { stage: { id: stage, default: "1-7" } }
    override_strategy: merge
    overrides:
      - { if: { weekdays: [Tue], timezone: Game }, params: { stage: AP-5 } }
      - { if: { weekdays: [Tue], timezone: Game }, inputs: { stage: { description: a stage } } }
"#;
        assert_eq!(
            Run::new(yaml).error(),
            "`tasks[0]`: `overrides[1]` does not fit the overrides applied before it: `stage`: \
             missing field `type`"
        );
    }

    #[test]
    fn side_story_is_only_checked_if_needed() {
        let yaml = r#"
version: 2
tasks:
  - type: Mall
    if: { all: [{ weekdays: [Mon], timezone: Game }, { on_side_story: true }] }
  - type: Award
    if: { on_side_story: true }
"#;
        let run = Run::new(yaml);
        let calls = Cell::new(0);
        let mut args = EvaluateArgs {
            context: &run.context,
            now: run.now,
            is_side_story_open: &|| {
                calls.set(calls.get() + 1);
                Ok(true)
            },
            answers: &run.answers,
            config_dir: Path::new("/config"),
        };
        let accounts = run.file.evaluate(&args, &mut Resolver::batch()).unwrap();
        assert_eq!(calls.get(), 1);
        assert_eq!(sessions(&accounts)[0].tasks, [task(
            TaskType::Award,
            json!({})
        )]);

        args.is_side_story_open = &|| Err("no such file".into());
        let error = run
            .file
            .evaluate(&args, &mut Resolver::batch())
            .unwrap_err();
        assert_eq!(error.to_string(), "failed to check for an open side story");
    }

    #[test]
    fn accounts_without_tasks_are_left_out() {
        let yaml = r#"
version: 2
tasks:
  - { type: Mall, if: { weekdays: [Mon], timezone: Game } }
  - { type: Fight, params: { enable: false }, inputs: { stage: { type: string } } }
sessions: [{ account: main }, { account: alt, tasks: [{ type: Award }] }]
"#;
        let accounts = Run::new(yaml).batch();
        assert_eq!(accounts[0].login, None);
        let [mall, fight] = &accounts[0].tasks[..] else {
            panic!("there are two tasks");
        };
        assert!(matches!(
            mall.outcome,
            TaskOutcome::Skipped(SkipReason::Condition(_))
        ));
        assert_eq!(
            fight.outcome,
            TaskOutcome::Skipped(SkipReason::Disabled(None))
        );
        assert_eq!(sessions(&accounts), [session("alt", vec![task(
            TaskType::Award,
            json!({})
        )])]);
    }

    #[test]
    fn disabled_task_asks_for_nothing_else() {
        let yaml = r#"
version: 2
tasks:
  - type: Fight
    inputs: { stage: { id: stage, type: string }, enable: { id: use, default: true } }
"#;
        let run = Run::new(yaml).answer("use", "false").answer("stage", "1-7");
        let accounts = run.batch();
        let TaskOutcome::Skipped(SkipReason::Disabled(Some(answer))) =
            &accounts[0].tasks[0].outcome
        else {
            panic!("the task is disabled by an answer");
        };
        assert_eq!(answer.source, AnswerSource::CommandLine);
        assert!(accounts[0].uses_answer("use"));
        assert!(!accounts[0].uses_answer("stage"));

        let mut output = Vec::new();
        let accounts = Run::new(yaml)
            .with(&mut Resolver::io(&mut "\nCE-6\n".as_bytes(), &mut output))
            .unwrap();
        let output = String::from_utf8(output).unwrap();
        assert!(output.find("enable") < output.find("stage"), "{output}");
        let TaskParams::Fight(params) = &sessions(&accounts)[0].tasks[0].params else {
            panic!("expected Fight");
        };
        assert_eq!(params.enable, Some(true));
        assert_eq!(params.stage.as_deref(), Some("CE-6"));
    }

    #[test]
    fn default_account() {
        let yaml = |start_game| {
            format!("{{ version: 2, start_game: {start_game}, tasks: [{{ type: Award }}] }}")
        };
        let award = task(TaskType::Award, json!({}));
        let expected = session("1234", vec![award.clone()]);
        let run = Run::new(&yaml(true));
        assert_eq!(sessions(&run.account("1234").batch()), [expected]);

        let mut current = SessionPlan {
            name: None,
            login: Some(Login { account: None }),
            tasks: vec![award],
        };
        assert_eq!(sessions(&Run::new(&yaml(true)).batch()), [current.clone()]);
        // Without a login, it may be another account.
        current.login = None;
        let run = Run::new(&yaml(false));
        assert_eq!(sessions(&run.account("1234").batch()), [current]);
    }

    #[test]
    fn sessions_need_a_client_that_can_switch_accounts() {
        let mut run = Run::new(DAILY);
        run.context.client_type = ClientType::YoStarEN;
        assert_eq!(
            run.error(),
            "client type `YoStarEN` does not support switching accounts, remove `sessions`"
        );
    }

    #[test]
    fn relative_files_are_in_the_config_directory() {
        let absolute = std::env::temp_dir().join("plan.json");
        for (filename, expected) in [
            (
                Path::new("plan.json"),
                Path::new("/config").join("infrast").join("plan.json"),
            ),
            (&absolute, absolute.clone()),
        ] {
            let yaml = json!({
                "version": 2,
                "tasks": [{ "type": "Infrast", "params": { "filename": filename } }],
            });
            let sessions = sessions(&Run::new(&yaml.to_string()).batch());
            let TaskParams::Infrast(params) = &sessions[0].tasks[0].params else {
                panic!("expected Infrast");
            };
            assert_eq!(params.filename.as_deref(), expected.to_str());
        }
    }
}
