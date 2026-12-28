use std::fmt;

use jiff::{SignedDuration, Timestamp, tz::TimeZone};
use maa_run_types::{RunStatus, TaskState, TaskStatus};

const LINE_SEP: &str = "----------------------------------------";

/// The results of a run, grouped by account.
pub struct Summary<'a> {
    status: &'a RunStatus,
    timezone: TimeZone,
}

impl<'a> Summary<'a> {
    pub fn new(status: &'a RunStatus) -> Self {
        Self {
            status,
            timezone: TimeZone::system(),
        }
    }

    fn time(&self, time: Timestamp) -> impl fmt::Display {
        time.to_zoned_datetime(self.timezone.clone())
            .strftime("%H:%M:%S")
    }

    fn write_task(&self, f: &mut fmt::Formatter, task: &TaskStatus) -> fmt::Result {
        let name = task.name.as_deref().unwrap_or(task.kind.to_str());
        write!(f, "{LINE_SEP}\n[{name}]")?;
        match (task.started_at, task.ended_at) {
            (Some(start), Some(end)) => write!(
                f,
                " {} - {} ({:#})",
                self.time(start),
                self.time(end),
                SignedDuration::from_secs(end.duration_since(start).as_secs())
            )?,
            (Some(start), None) => write!(f, " {} -", self.time(start))?,
            (None, _) => {}
        }
        let state = match task.state {
            TaskState::Pending | TaskState::Skipped => "Unstarted",
            TaskState::Running => "Unfinished",
            TaskState::Succeeded => "Completed",
            TaskState::Failed => "Error",
            TaskState::Stopped => "Stopped",
            TaskState::Unknown => "Unknown",
        };
        writeln!(f, " {state}")?;
        match &task.detail {
            Some(detail) => write!(f, "{detail}"),
            None => Ok(()),
        }
    }
}

impl fmt::Display for Summary<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Summary")?;
        for session in &self.status.sessions {
            if let Some(name) = &session.name {
                writeln!(f, "{LINE_SEP}\nAccount {name}")?;
            }
            for task in &session.tasks {
                self.write_task(f, task)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_run_types::{Phase, SessionStatus};
    use maa_types::TaskType;

    use super::*;

    #[test]
    fn tasks_are_grouped_by_account() {
        let task = |kind, state, time: [Option<&str>; 2]| {
            let [started_at, ended_at] = time.map(|time| time.map(|time| time.parse().unwrap()));
            TaskStatus {
                name: None,
                kind,
                state,
                started_at,
                ended_at,
                detail: None,
            }
        };
        let start = Some("2026-12-21T10:00:00Z");
        let shop = TaskStatus {
            name: Some("shop".to_owned()),
            ..task(TaskType::Mall, TaskState::Unknown, [start, None])
        };
        let status = RunStatus {
            phase: Phase::Running,
            sessions: vec![
                SessionStatus {
                    name: Some("1234".to_owned()),
                    tasks: vec![
                        task(TaskType::StartUp, TaskState::Succeeded, [
                            start,
                            Some("2026-12-21T10:01:05Z"),
                        ]),
                        shop,
                    ],
                },
                SessionStatus {
                    name: Some("5678".to_owned()),
                    tasks: vec![task(TaskType::StartUp, TaskState::Skipped, [None, None])],
                },
            ],
            errors: Vec::new(),
        };
        let summary = Summary {
            timezone: TimeZone::UTC,
            ..Summary::new(&status)
        };
        let separator = "----------------------------------------\n";
        assert_eq!(
            summary.to_string(),
            [
                "Summary\n",
                "Account 1234\n",
                "[StartUp] 10:00:00 - 10:01:05 (1m 5s) Completed\n",
                "[shop] 10:00:00 - Unknown\n",
                "Account 5678\n",
                "[StartUp] Unstarted\n",
            ]
            .join(separator)
        );
    }
}
