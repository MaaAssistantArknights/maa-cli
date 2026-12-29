use std::fmt;

use jiff::{SignedDuration, Timestamp, tz::TimeZone};
use maa_run_types::{RunStatus, TaskDetail, TaskState, TaskStatus};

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
        let name = task.display_name();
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
            TaskState::Pending => "Pending",
            TaskState::Skipped => "Skipped",
            TaskState::Running => "Running",
            TaskState::Succeeded => "Completed",
            TaskState::Failed => "Error",
            TaskState::Stopped => "Stopped",
            TaskState::Unknown => "Unknown",
        };
        writeln!(f, " {state}")?;
        if matches!(task.state, TaskState::Pending | TaskState::Skipped) {
            return Ok(());
        }
        let (done, count, what) = match &task.detail {
            TaskDetail::Depot(scan) => (scan.done, scan.data.len(), "item types"),
            TaskDetail::OperBox(scan) => (scan.done, scan.own_opers.len(), "operators"),
            detail => return write!(f, "{detail}"),
        };
        if done || count != 0 {
            let suffix = if done { "" } else { " (partial)" };
            writeln!(f, "Recognized {count} {what}{suffix}")?;
        }
        // The last recognition callback can precede a task failure.
        if done
            && matches!(
                task.state,
                TaskState::Failed | TaskState::Unknown | TaskState::Stopped
            )
        {
            writeln!(f, "Recognition results may be incomplete.")?;
        }
        Ok(())
    }
}

impl fmt::Display for Summary<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let title = if self.status.phase.is_finished() {
            "Summary"
        } else {
            "Progress"
        };
        writeln!(f, "{title}")?;
        for session in &self.status.sessions {
            if let Some(name) = &session.name {
                writeln!(f, "{LINE_SEP}\nAccount {name}")?;
            }
            if session.relogins > 0 {
                writeln!(f, "Successful re-logins: {}", session.relogins)?;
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
    use maa_run_types::{Outcome, Phase, SessionStatus};
    use maa_types::TaskType;

    use super::*;

    #[test]
    fn failed_recognition_can_still_have_a_final_snapshot() {
        let mut task = TaskStatus::new(None, TaskType::Depot);
        task.state = TaskState::Failed;
        let TaskDetail::Depot(depot) = &mut task.detail else {
            unreachable!()
        };
        depot.done = true;
        depot.data.insert("30011".into(), 10);
        let status = RunStatus {
            phase: Phase::Finished(Outcome::Failed),
            sessions: vec![SessionStatus {
                name: None,
                relogins: 0,
                tasks: vec![task],
            }],
            errors: Vec::new(),
        };
        let output = Summary::new(&status).to_string();
        assert!(output.contains("Recognized 1"), "{output}");
        assert!(output.contains("may be incomplete"), "{output}");
    }

    #[test]
    fn tasks_are_grouped_by_account() {
        let task = |kind, state, time: [Option<&str>; 2]| {
            let [started_at, ended_at] = time.map(|time| time.map(|time| time.parse().unwrap()));
            TaskStatus {
                name: None,
                state,
                started_at,
                ended_at,
                detail: TaskDetail::new(kind),
            }
        };
        let start = Some("2026-12-21T10:00:00Z");
        let shop = TaskStatus {
            name: Some("shop".to_owned()),
            ..task(TaskType::Mall, TaskState::Unknown, [start, None])
        };
        let status = RunStatus {
            phase: Phase::Finished(Outcome::Failed),
            sessions: vec![
                SessionStatus {
                    name: Some("1234".to_owned()),
                    relogins: 2,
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
                    relogins: 0,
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
                "Account 1234\nSuccessful re-logins: 2\n",
                "[StartUp] 10:00:00 - 10:01:05 (1m 5s) Completed\n",
                "[shop] 10:00:00 - Unknown\n",
                "Account 5678\n",
                "[StartUp] Skipped\n",
            ]
            .join(separator)
        );
    }
}
