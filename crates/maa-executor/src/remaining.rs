use maa_task_params::{Count, Fight, InfrastMode, TaskParams};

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
pub(crate) fn rest(task: &TaskPlan, done: &TaskDetail) -> Rest {
    let mut rest = task.clone();
    let finished = match (&mut rest.params, done) {
        // This always starts with the first stage again.
        (TaskParams::Fight(params), _) if reopens_event(params) => return Rest::Unknown,
        (TaskParams::Fight(params), TaskDetail::Fight(done)) => {
            lower(params.medicine.as_mut(), done.medicine.into());
            lower(params.stone.as_mut(), done.stone.into());
            let mut finished = lower(params.times.as_mut(), done.times.into());
            if let Some(drops) = &mut params.drops {
                for item in done.settlements.iter().flat_map(|s| &s.drops) {
                    finished |= lower(drops.get_mut(&item.id), item.count.into());
                }
            }
            finished
        }
        (TaskParams::Recruit(params), TaskDetail::Recruit(done)) => {
            let recruited = done.count(RecruitAction::Recruited);
            lower(params.times.as_mut(), recruited as i64)
        }
        (TaskParams::Roguelike(params), TaskDetail::Roguelike(done)) => {
            let explorations = &done.explorations;
            // The last one may be continued even if no other one can be started.
            let (starts, investments) = params.limits_mut();
            lower(starts.as_mut(), explorations.len() as i64);
            let invested = explorations.iter().filter_map(|e| e.invested).sum();
            lower(investments.as_mut(), invested)
        }
        // This would change the shifts again.
        (TaskParams::Infrast(params), _) if params.mode() == Some(InfrastMode::Rotation) => {
            return Rest::Unknown;
        }
        (TaskParams::Mall(params), _) => {
            // The battle for credits may have been fought already.
            if let Some(credit_fight) = &mut params.credit_fight {
                *credit_fight = false;
            }
            false
        }
        (
            TaskParams::Infrast(_)
            | TaskParams::Award(_)
            | TaskParams::Depot(_)
            | TaskParams::OperBox(_),
            _,
        ) => false,
        _ => return Rest::Unknown,
    };
    if finished {
        Rest::Nothing
    } else {
        Rest::Task(rest)
    }
}

/// Returns whether a `Fight` task goes through all stages of an event that has been opened again.
fn reopens_event(params: &Fight) -> bool {
    const PREFIX: &str = "SSReopen-";
    let stage = params.stage.as_deref();
    let prefix = stage.and_then(|stage| stage.get(..PREFIX.len()));
    prefix.is_some_and(|prefix| prefix.eq_ignore_ascii_case(PREFIX))
}

/// Lowers a limit by what is done, and returns whether it has been reached. Does nothing if there
/// is no such limit.
fn lower(limit: Option<&mut Count>, done: i64) -> bool {
    if done > 0
        && let Some(limit) = limit
    {
        *limit = limit.remaining(done);
        return *limit == Count::MIN;
    }
    false
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_run_types::Settlement;
    use maa_types::TaskType;
    use serde_json::{Value, json};

    use super::*;
    use crate::{
        DetectedTags, Exploration, FightDetail, InfrastDetail, ItemDrop, RecruitDetail,
        RoguelikeDetail,
    };

    fn rest_of(done: &TaskDetail, params: Value) -> Rest {
        let Value::Object(params) = params else {
            panic!("not an object");
        };
        let task = TaskPlan {
            name: None,
            params: TaskParams::from_params(done.kind(), params).unwrap(),
        };
        rest(&task, done)
    }

    #[track_caller]
    fn check(done: &TaskDetail, params: Value, expected: Value) {
        match rest_of(done, params) {
            Rest::Task(task) => assert_eq!(json!(task.params.as_params()), expected),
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
        let done = TaskDetail::Fight(FightDetail {
            times: 3,
            medicine: 1,
            stone: 2,
            settlements: vec![
                Settlement {
                    stage: "1-7".into(),
                    times: Some(2),
                    drops: vec![item("30011", 3), item("30012", 1)],
                },
                Settlement {
                    stage: "1-7".into(),
                    times: None,
                    drops: vec![item("30011", 1)],
                },
            ],
            ..Default::default()
        });
        check(
            &done,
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
        check(&done, stage.clone(), stage);

        for (params, expected) in [
            (json!({ "times": 3 }), Rest::Nothing),
            (
                json!({ "times": 9, "drops": { "30062": 5, "30011": 4 } }),
                Rest::Nothing,
            ),
            (json!({ "stage": "SSReopen-OF" }), Rest::Unknown),
            (json!({ "stage": "ssreopen-of", "times": 3 }), Rest::Unknown),
        ] {
            assert_eq!(rest_of(&done, params), expected);
        }
    }

    #[test]
    fn recruit() {
        let slot = |action| DetectedTags {
            tags: vec![],
            level: 3,
            action,
        };
        let done = TaskDetail::Recruit(RecruitDetail {
            detected: vec![
                slot(Some(RecruitAction::Refreshed)),
                slot(Some(RecruitAction::Recruited)),
                slot(None),
            ],
        });
        let times = |times: i32| json!({ "times": times });
        check(&done, times(4), times(3));
        assert_eq!(rest_of(&done, times(1)), Rest::Nothing);
    }

    #[test]
    fn roguelike() {
        let exploration = |invested| Exploration {
            invested,
            ..Default::default()
        };
        let done = TaskDetail::Roguelike(RoguelikeDetail {
            explorations: vec![exploration(Some(20)), exploration(None)],
        });
        let limits = |starts: i32, investments: i32| json!({ "starts_count": starts, "investments_count": investments });
        check(&done, limits(5, 100), limits(3, 80));
        check(&done, limits(2, 100), limits(0, 80));
        let rest = rest_of(&done, limits(5, 20));
        assert_eq!(rest, Rest::Nothing);
    }

    #[test]
    fn other_tasks() {
        let infrast = TaskDetail::Infrast(InfrastDetail::default());
        for params in [
            json!({"mode": 0}),
            json!({"mode": 10000, "filename": "base.json"}),
        ] {
            check(&infrast, params.clone(), params);
        }
        let rotation = json!({ "mode": 20000 });
        let rest = rest_of(&infrast, rotation);
        assert_eq!(rest, Rest::Unknown);

        check(
            &TaskDetail::Mall,
            json!({ "shopping": true, "credit_fight": true }),
            json!({ "shopping": true, "credit_fight": false }),
        );
        for kind in [TaskType::Award, TaskType::Depot, TaskType::OperBox] {
            check(&TaskDetail::new(kind), json!({ "a": 1 }), json!({ "a": 1 }));
        }
        assert_eq!(
            rest_of(&TaskDetail::Copilot, json!({"filename":"plan.json"})),
            Rest::Unknown
        );
        for kind in [TaskType::StartUp, TaskType::Custom] {
            assert_eq!(rest_of(&TaskDetail::new(kind), json!({})), Rest::Unknown);
        }
    }
}
