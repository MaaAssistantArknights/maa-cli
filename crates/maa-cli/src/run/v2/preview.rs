use std::fmt;

use maa_config::task::{
    AccountTasks, Answer, AnswerSource, EvaluatedTask, SkipReason, TaskOutcome,
};
use maa_run_types::{Login, RunPlan, StopEnv, mask};
use maa_task_params::TaskParams;
use maa_types::TaskType;
use serde_json::Value;

/// What a run would do, for `--dry-run`.
pub struct Preview<'a> {
    /// The tasks of a task file, including skipped ones. Without them, the plan is shown.
    pub accounts: Option<&'a [AccountTasks]>,
    pub plan: &'a RunPlan,
}

impl fmt::Display for Preview<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(accounts) = self.accounts {
            for account in accounts {
                write_account(f, account.account.as_deref(), account.login.as_ref())?;
                for task in &account.tasks {
                    write_task(f, task)?;
                }
            }
        } else {
            for session in &self.plan.sessions {
                write_account(f, session.name.as_deref(), session.login.as_ref())?;
                for task in &session.tasks {
                    write_kind(f, task.params.kind(), task.name.as_deref())?;
                    write_params(f, &task.params)?;
                }
            }
        }
        if self.accounts.is_some() && self.plan.sessions.is_empty() {
            return writeln!(f, "Nothing to do");
        }
        if self.plan.environment.stop == StopEnv::IfStarted {
            writeln!(
                f,
                "Stop the environment if this run has started it, otherwise close the game"
            )
        } else if self.plan.close_game {
            writeln!(f, "Close the game")
        } else {
            Ok(())
        }
    }
}

fn write_account(
    f: &mut fmt::Formatter,
    account: Option<&str>,
    login: Option<&Login>,
) -> fmt::Result {
    writeln!(f, "Account {}", account.unwrap_or("(current)"))?;
    if login.is_some() {
        writeln!(f, "- {}", TaskType::StartUp)?;
    }
    Ok(())
}

fn write_kind(f: &mut fmt::Formatter, kind: TaskType, name: Option<&str>) -> fmt::Result {
    write!(f, "- {kind}")?;
    if let Some(name) = name {
        write!(f, " ({name})")?;
    }
    Ok(())
}

/// Writes the parameters, but hides most of the report IDs.
fn write_params(f: &mut fmt::Formatter, params: &TaskParams) -> fmt::Result {
    let mut params = serde_json::to_value(params.as_params()).map_err(|_| fmt::Error)?;
    for name in ["penguin_id", "yituliu_id"] {
        if let Some(Value::String(secret)) = params.get_mut(name) {
            *secret = mask(secret);
        }
    }
    writeln!(f, ": {params}")
}

fn write_task(f: &mut fmt::Formatter, task: &EvaluatedTask) -> fmt::Result {
    write_kind(f, task.kind, task.name.as_deref())?;
    match &task.outcome {
        TaskOutcome::Skipped(SkipReason::Condition(condition)) => {
            writeln!(f, ": skipped, condition not met: {condition}")
        }
        TaskOutcome::Skipped(SkipReason::Disabled(answer)) => {
            writeln!(f, ": skipped, disabled")?;
            answer.iter().try_for_each(|answer| write_answer(f, answer))
        }
        TaskOutcome::Planned {
            params,
            overrides,
            answers,
        } => {
            write_params(f, params)?;
            for index in overrides {
                writeln!(f, "  overrides[{index}] applies")?;
            }
            answers
                .iter()
                .try_for_each(|answer| write_answer(f, answer))
        }
    }
}

fn write_answer(f: &mut fmt::Formatter, answer: &Answer) -> fmt::Result {
    let source = match answer.source {
        AnswerSource::CommandLine => "`--set`",
        AnswerSource::Session => "`set` of the session",
        AnswerSource::Resolver => "its input",
    };
    writeln!(f, "  {} comes from {source}", answer.param)
}
