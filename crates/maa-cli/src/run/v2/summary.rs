use std::{fmt, path::Path};

use jiff::{SignedDuration, Timestamp, tz::TimeZone};
use maa_executor::{RunStatus, TaskState, TaskStatus};

const LINE_SEP: &str = "----------------------------------------";

/// The results of a run, grouped by account.
pub struct Summary<'a> {
    status: &'a RunStatus,
    device_dir: &'a Path,
    timezone: TimeZone,
}

impl<'a> Summary<'a> {
    pub fn new(status: &'a RunStatus, device_dir: &'a Path) -> Self {
        Self {
            status,
            device_dir,
            timezone: TimeZone::system(),
        }
    }

    fn time(&self, time: Timestamp) -> impl fmt::Display {
        time.to_zoned_datetime(self.timezone.clone())
            .strftime("%H:%M:%S")
    }

    fn write_header(&self, f: &mut fmt::Formatter, task: &TaskStatus) -> fmt::Result {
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
            TaskState::Pending | TaskState::Skipped => "Not started",
            TaskState::Running => "Unfinished",
            TaskState::Succeeded => "Completed",
            TaskState::Failed => "Failed",
            TaskState::Stopped => "Stopped",
            TaskState::Unknown => "Unknown",
        };
        write!(f, " {state}")
    }
}

impl fmt::Display for Summary<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Summary")?;
        let mut screenshots = false;
        for session in &self.status.sessions {
            if let Some(name) = &session.name {
                writeln!(f, "{LINE_SEP}\nAccount {name}")?;
            }
            for task in &session.tasks {
                self.write_header(f, task)?;
                if let (TaskState::Failed, Some(error)) = (task.state, &task.error) {
                    write!(f, ": {error}")?;
                    screenshots = true;
                }
                writeln!(f)?;
                if let Some(detail) = &task.detail {
                    write!(f, "{detail}")?;
                }
            }
        }
        if screenshots {
            let path = self.device_dir.join("debug").join("interface");
            let path = path.display();
            writeln!(f, "{LINE_SEP}\nScreenshots of failed tasks: {path}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_executor::{Phase, SessionStatus};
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
                error: None,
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
        let mut status = RunStatus {
            phase: Phase::Running,
            sessions: vec![
                SessionStatus {
                    name: Some("1**4".to_owned()),
                    tasks: vec![
                        task(TaskType::StartUp, TaskState::Succeeded, [
                            start,
                            Some("2026-12-21T10:01:05Z"),
                        ]),
                        shop,
                    ],
                },
                SessionStatus {
                    name: Some("5**8".to_owned()),
                    tasks: vec![task(TaskType::StartUp, TaskState::Skipped, [None, None])],
                },
            ],
            errors: Vec::new(),
        };
        let dir = Path::new("device");
        let summary = Summary {
            timezone: TimeZone::UTC,
            ..Summary::new(&status, dir)
        };
        let separator = "----------------------------------------\n";
        assert_eq!(
            summary.to_string(),
            [
                "Summary\n",
                "Account 1**4\n",
                "[StartUp] 10:00:00 - 10:01:05 (1m 5s) Completed\n",
                "[shop] 10:00:00 - Unknown\n",
                "Account 5**8\n",
                "[StartUp] Not started\n",
            ]
            .join(separator)
        );

        let shop = &mut status.sessions[0].tasks[1];
        shop.state = TaskState::Failed;
        shop.error = Some("Stuck at CreditShop".to_owned());
        let summary = Summary::new(&status, dir).to_string();
        assert!(summary.contains(" Failed: Stuck at CreditShop\n"));
        let path = dir.join("debug").join("interface");
        assert!(summary.ends_with(&format!(
            "Screenshots of failed tasks: {}\n",
            path.display()
        )));
    }
}
