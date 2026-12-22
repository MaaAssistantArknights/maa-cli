use std::fmt;

use jiff::{Timestamp, tz::TimeZone};
use maa_daemon::{RunPlan, RunStatus, TaskPlan, TaskState, TaskStatus};

use super::task_name;
use crate::run::callback::summary::{FormattedDuration, LINE_SEP};

/// The results of a run, grouped by account.
pub(super) struct Summary<'a> {
    plan: &'a RunPlan,
    status: &'a RunStatus,
    timezone: TimeZone,
}

impl<'a> Summary<'a> {
    pub fn new(plan: &'a RunPlan, status: &'a RunStatus) -> Self {
        Self {
            plan,
            status,
            timezone: TimeZone::system(),
        }
    }

    fn time(&self, time: Timestamp) -> impl fmt::Display {
        time.to_zoned_datetime(self.timezone.clone())
            .strftime("%H:%M:%S")
    }

    fn write_task(&self, f: &mut fmt::Formatter, name: &str, task: &TaskStatus) -> fmt::Result {
        write!(f, "{LINE_SEP}\n[{name}]")?;
        match (task.started_at, task.ended_at) {
            (Some(start), Some(end)) => write!(
                f,
                " {} - {} ({})",
                self.time(start),
                self.time(end),
                FormattedDuration::from(end.duration_since(start))
            )?,
            (Some(start), None) => write!(f, " {} -", self.time(start))?,
            _ => {}
        }
        let state = match task.state {
            TaskState::Pending | TaskState::Skipped => "Unstarted",
            TaskState::Running | TaskState::Unknown => "Unfinished",
            TaskState::Succeeded => "Completed",
            TaskState::Failed => "Error",
            TaskState::Stopped => "Stopped",
        };
        writeln!(f, " {state}")?;
        if let Some(detail) = &task.detail {
            write!(f, "{detail}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Summary<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Summary")?;
        for (plan, status) in self.plan.sessions.iter().zip(&self.status.sessions) {
            if let (Some(name), true) = (&plan.name, self.plan.sessions.len() > 1) {
                writeln!(f, "{LINE_SEP}\nAccount {name}")?;
            }
            let plans = plan
                .setup
                .iter()
                .chain(&plan.tasks)
                .map(|task: &TaskPlan| task);
            let statuses = status.setup.iter().chain(&status.tasks);
            for (plan, status) in plans.zip(statuses) {
                self.write_task(f, task_name(plan), status)?;
            }
        }
        if let Some(finish) = &self.status.finish {
            self.write_task(f, "CloseDown", finish)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::json;

    use super::*;

    fn display(plan: serde_json::Value, status: serde_json::Value) -> String {
        let plan = serde_json::from_value(plan).unwrap();
        let status = serde_json::from_value(status).unwrap();
        Summary {
            timezone: TimeZone::UTC,
            ..Summary::new(&plan, &status)
        }
        .to_string()
    }

    fn task(state: &str) -> serde_json::Value {
        json!({ "state": state, "started_at": null, "ended_at": null, "detail": null })
    }

    #[test]
    fn single_task() {
        let plan = json!({ "sessions": [{ "name": "1**4", "tasks": [{ "task_type": "Mall" }] }] });
        let status = json!({
            "seq": 1,
            "state": { "Finished": "Succeeded" },
            "sessions": [{ "setup": null, "tasks": [{
                "state": "Succeeded",
                "started_at": "2026-12-21T10:00:00Z",
                "ended_at": "2026-12-21T10:01:05Z",
                "detail": null,
            }] }],
            "finish": null,
            "errors": [],
        });
        assert_eq!(
            display(plan, status),
            "Summary\n\
             ----------------------------------------\n\
             [Mall] 10:00:00 - 10:01:05 (1m 5s) Completed\n"
        );
    }

    #[test]
    fn accounts_are_separated() {
        let session = |name: &str| {
            json!({
                "name": name,
                "setup": { "task_type": "StartUp" },
                "tasks": [{ "name": "daily", "task_type": "Fight" }],
            })
        };
        let plan = json!({ "sessions": [session("1**4"), session("5**8")], "finish": "CloseGame" });
        let status = json!({
            "seq": 1,
            "state": { "Finished": "Failed" },
            "sessions": [
                { "setup": task("Failed"), "tasks": [task("Skipped")] },
                { "setup": task("Succeeded"), "tasks": [task("Unknown")] },
            ],
            "finish": task("Skipped"),
            "errors": [],
        });
        let separator = "----------------------------------------\n";
        assert_eq!(
            display(plan, status),
            [
                "Summary\n",
                "Account 1**4\n",
                "[StartUp] Error\n",
                "[daily] Unstarted\n",
                "Account 5**8\n",
                "[StartUp] Completed\n",
                "[daily] Unfinished\n",
                "[CloseDown] Unstarted\n",
            ]
            .join(separator)
        );
    }
}
