use std::fmt;

use maa_config::{
    PROFILE_PARAMS,
    task::{AccountReport, AnswerSource, SkipReason, TaskOutcome, mask},
};
use maa_daemon::{Finish, RunPlan, TaskPlan, TaskPosition};
use serde_json::Value;

use super::task_name;

/// What a run would do, for `--dry-run`. Accounts and report IDs are masked.
pub(super) struct Preview<'a> {
    accounts: &'a [AccountReport],
    plan: &'a RunPlan,
}

impl<'a> Preview<'a> {
    /// `accounts` is empty for a preset command, which has no conditions or questions.
    pub fn new(accounts: &'a [AccountReport], plan: &'a RunPlan) -> Self {
        Self { accounts, plan }
    }

    fn task(&self, position: TaskPosition) -> Option<&TaskPlan> {
        match position {
            TaskPosition::Setup { session } => self.plan.sessions.get(session)?.setup.as_ref(),
            TaskPosition::Task { session, index } => {
                self.plan.sessions.get(session)?.tasks.get(index)
            }
            TaskPosition::Finish => None,
        }
    }
}

impl fmt::Display for Preview<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.accounts.is_empty() {
            for task in self.plan.sessions.iter().flat_map(|session| &session.tasks) {
                write_task(f, task)?;
            }
            return Ok(());
        }

        for account in self.accounts {
            writeln!(
                f,
                "Account: {}",
                account.account.as_deref().unwrap_or("current")
            )?;
            let mut session = None;
            for task in &account.tasks {
                let name = task.name.as_deref().unwrap_or(task.task_type.to_str());
                match &task.outcome {
                    TaskOutcome::Skipped(reason) => {
                        write!(f, "- {name}: skipped, ")?;
                        match (reason, &task.condition) {
                            (SkipReason::ConditionNotMet, Some(condition)) => {
                                writeln!(f, "condition not met: {condition}")?;
                            }
                            (SkipReason::ConditionNotMet, None) => {
                                writeln!(f, "condition not met")?
                            }
                            (SkipReason::Disabled, _) => writeln!(f, "disabled")?,
                        }
                    }
                    TaskOutcome::Planned {
                        position,
                        overrides,
                        answers,
                    } => {
                        // The login that was added in front of the tasks of the account.
                        if session != position.session() {
                            session = position.session();
                            let setup = session.map(|session| TaskPosition::Setup { session });
                            if let Some(setup) = setup.filter(|setup| setup != position)
                                && let Some(task) = self.task(setup)
                            {
                                write_task(f, task)?;
                            }
                        }
                        if let Some(task) = self.task(*position) {
                            write_task(f, task)?;
                        }
                        for index in overrides {
                            writeln!(f, "  overrides[{index}] applied")?;
                        }
                        for answer in answers {
                            let input = answer.id.as_deref().or(answer.description.as_deref());
                            let source = match answer.source {
                                AnswerSource::CommandLine => "--set",
                                AnswerSource::Session => "`set` of the session",
                                AnswerSource::Terminal => "the terminal",
                                AnswerSource::Default => "the default",
                            };
                            writeln!(f, "  {} from {source}", input.unwrap_or("input"))?;
                        }
                    }
                }
            }
        }
        if self.plan.sessions.is_empty() {
            return writeln!(f, "Nothing to do");
        }
        let finish = match self.plan.finish {
            Finish::KeepRunning => "keep the game running",
            Finish::CloseGame => "close the game",
            Finish::StopEnv => "stop the environment",
            Finish::StopEnvIfStarted => {
                "stop the environment if this run starts it, otherwise close the game"
            }
        };
        writeln!(f, "Finally: {finish}")
    }
}

fn write_task(f: &mut fmt::Formatter, task: &TaskPlan) -> fmt::Result {
    let mut params = task.params.clone();
    for (name, value) in &mut params {
        let is_secret = name == "account_name" || name.ends_with("_id");
        if is_secret
            && PROFILE_PARAMS.contains(&name.as_str())
            && let Value::String(secret) = value
        {
            *secret = mask(secret);
        }
    }
    writeln!(f, "- {}: {}", task_name(task), Value::Object(params))
}
