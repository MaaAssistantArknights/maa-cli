use std::fmt;

use maa_config::{
    mask,
    task::{AccountTasks, Answer, AnswerSource, EvaluatedTask, SkipReason, TaskOutcome},
};
use maa_executor::{Finish, RunPlan};
use maa_types::TaskType;
use serde_json::{Map, Value};

/// What a run would do, for `--dry-run`.
pub struct Preview<'a> {
    pub accounts: &'a [AccountTasks],
    pub plan: &'a RunPlan,
}

impl fmt::Display for Preview<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for AccountTasks {
            account,
            login,
            tasks,
        } in self.accounts
        {
            writeln!(f, "Account {}", account.as_deref().unwrap_or("(current)"))?;
            if login.is_some() {
                writeln!(f, "- {}", TaskType::StartUp)?;
            }
            for task in tasks {
                write_task(f, task)?;
            }
        }
        if self.plan.sessions.is_empty() {
            return writeln!(f, "Nothing to do");
        }
        let finish = match self.plan.finish {
            Finish::KeepRunning => return Ok(()),
            Finish::CloseGame => "Close the game",
            Finish::StopEnv => "Stop the environment",
            Finish::StopEnvIfStarted => {
                "Stop the environment if this run has started it, otherwise close the game"
            }
        };
        writeln!(f, "{finish}")
    }
}

fn write_task(f: &mut fmt::Formatter, task: &EvaluatedTask) -> fmt::Result {
    write!(f, "- {}", task.kind.to_str())?;
    if let Some(name) = &task.name {
        write!(f, " ({name})")?;
    }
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
            writeln!(f, ": {}", Value::Object(masked(params)))?;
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

/// Hides most of the report IDs.
fn masked(params: &Map<String, Value>) -> Map<String, Value> {
    let mut params = params.clone();
    for name in ["penguin_id", "yituliu_id"] {
        if let Some(Value::String(secret)) = params.get_mut(name) {
            *secret = mask(secret);
        }
    }
    params
}
