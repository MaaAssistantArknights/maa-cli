use maa_types::TaskType;
use serde_json::{Map, Value};

use crate::{RecruitAction, TaskDetail, TaskPlan};

/// The rest of a task that was interrupted because the game went offline.
#[derive(Debug, PartialEq)]
pub(crate) enum Rest {
    /// A task that does the rest without doing anything twice.
    Task(TaskPlan),
    /// Nothing, because the task has already reached a limit.
    ///
    /// Lowering the limit to zero is not enough: MaaCore compares the drops only after another
    /// battle, and does not end an exploration that may not invest any more.
    Nothing,
    /// The progress of the task is unknown, so it could use up sanity again.
    Unknown,
}

/// Determines the rest of a task from what it has done.
///
/// MaaCore counts from zero when it starts a task again, so its limits are lowered. Tasks without
/// limits look at the game to find out what is left.
pub(crate) fn rest(task: &TaskPlan, done: Option<&TaskDetail>) -> Rest {
    let mut rest = task.clone();
    let params = &mut rest.params;
    let finished = match (task.kind, done) {
        // This always starts with the first stage again.
        (TaskType::Fight, _) if reopens_event(params) => return Rest::Unknown,
        (TaskType::Fight, Some(TaskDetail::Fight(done))) => {
            lower(params, "medicine", done.medicine.into());
            lower(params, "stone", done.stone.into());
            let mut finished = lower(params, "times", done.times.into());
            if let Some(Value::Object(drops)) = params.get_mut("drops") {
                for item in &done.total_drops {
                    finished |= lower(drops, &item.id, item.count.into());
                }
            }
            finished
        }
        (TaskType::Recruit, Some(TaskDetail::Recruit(done))) => {
            let recruited = done.count(RecruitAction::Recruited);
            lower(params, "times", recruited as i64)
        }
        (TaskType::Roguelike, Some(TaskDetail::Roguelike(done))) => {
            let explorations = &done.explorations;
            // The last one may be continued even if no other one can be started.
            lower(params, "starts_count", explorations.len() as i64);
            let invested = explorations.iter().filter_map(|e| e.invested).sum();
            lower(params, "investments_count", invested)
        }
        // This would change the shifts again.
        (TaskType::Infrast, _) if params.get("mode").is_some_and(|mode| *mode == ROTATION) => {
            return Rest::Unknown;
        }
        (TaskType::Mall, _) => {
            // The battle for credits may have been fought already.
            if let Some(credit_fight) = params.get_mut("credit_fight") {
                *credit_fight = false.into();
            }
            false
        }
        (TaskType::Infrast | TaskType::Award | TaskType::Depot | TaskType::OperBox, _) => false,
        _ => return Rest::Unknown,
    };
    if finished {
        Rest::Nothing
    } else {
        Rest::Task(rest)
    }
}

/// The mode of an `Infrast` task that uses the shifts prepared in the game.
const ROTATION: i32 = 20000;

/// Returns whether a `Fight` task goes through all stages of an event that has been opened again.
fn reopens_event(params: &Map<String, Value>) -> bool {
    const PREFIX: &str = "SSReopen-";
    let stage = params.get("stage").and_then(Value::as_str);
    let prefix = stage.and_then(|stage| stage.get(..PREFIX.len()));
    prefix.is_some_and(|prefix| prefix.eq_ignore_ascii_case(PREFIX))
}

/// Lowers a limit by what is done, and returns whether it has been reached. Does nothing if there
/// is no such limit.
fn lower(params: &mut Map<String, Value>, name: &str, done: i64) -> bool {
    if done > 0
        && let Some(value) = params.get_mut(name)
        && let Some(limit) = value.as_i64()
    {
        *value = (limit - done).max(0).into();
        return done >= limit;
    }
    false
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{
        DetectedTags, Exploration, FightDetail, InfrastDetail, ItemDrop, RecruitDetail,
        RoguelikeDetail,
    };

    fn rest_of(kind: TaskType, done: Option<TaskDetail>, params: Value) -> Rest {
        let Value::Object(params) = params else {
            panic!("not an object");
        };
        let task = TaskPlan {
            name: None,
            kind,
            params,
        };
        rest(&task, done.as_ref())
    }

    #[track_caller]
    fn check(kind: TaskType, done: Option<TaskDetail>, params: Value, expected: Value) {
        match rest_of(kind, done, params) {
            Rest::Task(task) => assert_eq!(Value::Object(task.params), expected),
            rest => panic!("{rest:?}"),
        }
    }

    #[test]
    fn fight() {
        let item = |id: &str, count| ItemDrop {
            id: id.to_owned(),
            name: String::new(),
            count,
        };
        let done = || {
            Some(TaskDetail::Fight(FightDetail {
                times: 3,
                medicine: 1,
                stone: 2,
                total_drops: vec![item("30011", 4), item("30012", 1)],
                ..Default::default()
            }))
        };
        check(
            TaskType::Fight,
            done(),
            json!({
                "stage": "1-7", "times": 10, "medicine": 2, "stone": 1, "series": 6,
                "drops": { "30011": 5, "30062": 5 },
            }),
            json!({
                "stage": "1-7", "times": 7, "medicine": 1, "stone": 0, "series": 6,
                "drops": { "30011": 1, "30062": 5 },
            }),
        );
        // Whatever is not limited stays so.
        let stage = json!({ "stage": "" });
        check(TaskType::Fight, done(), stage.clone(), stage);

        for (params, expected) in [
            (json!({ "times": 3 }), Rest::Nothing),
            (
                json!({ "times": 9, "drops": { "30062": 5, "30011": 4 } }),
                Rest::Nothing,
            ),
            (json!({ "stage": "SSReopen-OF" }), Rest::Unknown),
            (json!({ "stage": "ssreopen-of", "times": 3 }), Rest::Unknown),
        ] {
            assert_eq!(rest_of(TaskType::Fight, done(), params), expected);
        }
    }

    #[test]
    fn recruit() {
        let slot = |action| DetectedTags {
            tags: vec![],
            level: 3,
            action,
        };
        let done = || {
            Some(TaskDetail::Recruit(RecruitDetail {
                detected: vec![
                    slot(Some(RecruitAction::Refreshed)),
                    slot(Some(RecruitAction::Recruited)),
                    slot(None),
                ],
            }))
        };
        let times = |times: i32| json!({ "times": times });
        check(TaskType::Recruit, done(), times(4), times(3));
        assert_eq!(rest_of(TaskType::Recruit, done(), times(1)), Rest::Nothing);
    }

    #[test]
    fn roguelike() {
        let exploration = |invested| Exploration {
            invested,
            ..Default::default()
        };
        let done = || {
            Some(TaskDetail::Roguelike(RoguelikeDetail {
                explorations: vec![exploration(Some(20)), exploration(None)],
            }))
        };
        let limits = |starts: i32, investments: i32| json!({ "starts_count": starts, "investments_count": investments });
        check(TaskType::Roguelike, done(), limits(5, 100), limits(3, 80));
        check(TaskType::Roguelike, done(), limits(2, 100), limits(0, 80));
        let rest = rest_of(TaskType::Roguelike, done(), limits(5, 20));
        assert_eq!(rest, Rest::Nothing);
    }

    #[test]
    fn other_tasks() {
        let infrast = || Some(TaskDetail::Infrast(InfrastDetail::default()));
        for mode in [0, 10000] {
            let params = json!({ "mode": mode });
            check(TaskType::Infrast, infrast(), params.clone(), params);
        }
        let rotation = json!({ "mode": 20000 });
        let rest = rest_of(TaskType::Infrast, infrast(), rotation);
        assert_eq!(rest, Rest::Unknown);

        check(
            TaskType::Mall,
            None,
            json!({ "shopping": true, "credit_fight": true }),
            json!({ "shopping": true, "credit_fight": false }),
        );
        for kind in [TaskType::Award, TaskType::Depot, TaskType::OperBox] {
            check(kind, None, json!({ "a": 1 }), json!({ "a": 1 }));
        }
        for kind in [TaskType::Copilot, TaskType::StartUp, TaskType::Custom] {
            assert_eq!(rest_of(kind, None, json!({})), Rest::Unknown);
        }
    }
}
