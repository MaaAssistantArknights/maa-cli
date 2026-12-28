use anyhow::{Result, bail};
use maa_json_ext::object;
use maa_types::ClientType;
use serde_json::Value;

use crate::legacy::task::{Condition, TimeOffset};

/// Returns a condition in the format of config v2, or `None` if it is always met.
pub(super) fn convert(
    condition: &Condition,
    client: ClientType,
    notes: &mut Vec<String>,
) -> Result<Option<Value>> {
    // Serializing it normalizes names and times.
    let fields = serde_json::to_value(condition)?;
    let field = |name| fields.get(name).cloned();
    let mut list = |conditions: &[Condition]| {
        conditions
            .iter()
            .map(|condition| convert(condition, client, notes))
            .collect::<Result<Vec<_>>>()
    };

    Ok(Some(match condition {
        Condition::Always
        | Condition::Time {
            start: None,
            end: None,
            ..
        }
        | Condition::DateTime {
            start: None,
            end: None,
            ..
        } => return Ok(None),
        Condition::Weekday { timezone, .. } => object!(
            "weekdays" => @if_some field("weekdays"),
            "timezone" => timezone_of_day(*timezone, client),
        ),
        Condition::DayMod { timezone, .. } => object!(
            "divisor" => @if_some field("divisor"),
            "remainder" => @if_some field("remainder"),
            "timezone" => timezone_of_day(*timezone, client),
        ),
        Condition::Time { timezone, .. } => object!(
            "time_from" => @if_some field("start"),
            "time_until" => @if_some field("end"),
            "timezone" => timezone_of_clock(*timezone),
        ),
        Condition::DateTime { timezone, .. } => object!(
            "date_from" => @if_some field("start"),
            "date_until" => @if_some field("end"),
            "timezone" => timezone_of_clock(*timezone),
        ),
        Condition::OnSideStory { client: other } => {
            if other.to_resource() != client.to_resource() {
                notes.push(format!(
                    "`on_side_story` checks the client of the profile, but it was `{other}` before"
                ));
            }
            object!("on_side_story" => true)
        }
        Condition::And { conditions } => {
            let conditions: Vec<_> = list(conditions)?.into_iter().flatten().collect();
            if conditions.is_empty() {
                return Ok(None);
            }
            combine("all", conditions)
        }
        Condition::Or { conditions } => {
            let conditions: Option<_> = list(conditions)?.into_iter().collect();
            return Ok(conditions.map(|conditions| combine("any", conditions)));
        }
        Condition::Not { condition } => match convert(condition, client, notes)? {
            Some(condition) => object!("not" => condition),
            None => bail!("config v2 has no condition that is never met"),
        },
    }))
}

/// Returns a condition that is met if `all` or `any` of the others are.
pub(super) fn combine(name: &str, mut conditions: Vec<Value>) -> Value {
    if conditions.len() == 1 {
        conditions.remove(0)
    } else {
        [(name, conditions)].into_iter().collect()
    }
}

/// Returns the `timezone` of a condition on the day, `Game` for game time of the profile's client.
fn timezone_of_day(timezone: TimeOffset, client: ClientType) -> Value {
    match timezone {
        TimeOffset::Client(other) if other.server_time_zone() == client.server_time_zone() => {
            "Game".into()
        }
        timezone => timezone_of_clock(timezone),
    }
}

/// Returns the `timezone` of a condition on the time.
///
/// With a client, v1 reads the time in a time zone in which its day starts at midnight, while game
/// time of v2 is the time of the server, whose day starts at 4 o'clock.
fn timezone_of_clock(timezone: TimeOffset) -> Value {
    match timezone {
        TimeOffset::Client(client) => client.server_time_zone().into(),
        TimeOffset::TimeZone(hours) => hours.into(),
        TimeOffset::Local => "Local".into(),
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::collections::BTreeMap;

    use jiff::Timestamp;
    use maa_config::{
        TaskContext,
        task::{EvaluateArgs, TaskFile, TaskOutcome},
    };
    use maa_question::Resolver;
    use serde::Deserialize;
    use serde_json::json;

    use super::*;

    fn migrate(condition: Value, client: ClientType) -> (Condition, Option<Value>, Vec<String>) {
        let condition = Condition::deserialize(condition).unwrap();
        let mut notes = Vec::new();
        let converted = convert(&condition, client, &mut notes).unwrap();
        (condition, converted, notes)
    }

    fn is_met(condition: &Value, client: ClientType) -> bool {
        let file = TaskFile::deserialize(&json!({
            "version": 2,
            "start_game": false,
            "tasks": [{"type": "Award", "if": condition}],
        }));
        let args = EvaluateArgs {
            context: &TaskContext {
                client_type: client,
                ..TaskContext::default()
            },
            now: Timestamp::now(),
            is_side_story_open: &|| unreachable!(),
            answers: &BTreeMap::new(),
            config_dir: "".as_ref(),
        };
        let accounts = file.unwrap().evaluate(&args, &mut Resolver::batch());
        let outcome = &accounts.unwrap()[0].tasks[0].outcome;
        matches!(outcome, TaskOutcome::Planned { .. })
    }

    #[test]
    fn is_met_at_the_same_time() {
        let mut conditions = Vec::new();
        for day in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sunday"] {
            conditions.push(json!({"type": "Weekday", "weekdays": [day]}));
        }
        for remainder in 0..3 {
            conditions.push(json!({"type": "DayMod", "divisor": 3, "remainder": remainder}));
        }
        for hour in 0..24 {
            let time = |hour| format!("{:02}:00:00", hour % 24);
            conditions.push(json!({"type": "Time", "start": time(hour)}));
            let (start, end) = (time(hour), time(hour + 1));
            conditions.push(json!({"type": "Time", "start": start, "end": end}));
        }
        let timezones = [
            json!(null),
            json!(8),
            json!(-11),
            json!("Official"),
            json!("YoStarEN"),
            json!("YoStarJP"),
        ];
        for client in [ClientType::Bilibili, ClientType::YoStarEN] {
            for condition in &conditions {
                for timezone in &timezones {
                    let mut condition = condition.clone();
                    if !timezone.is_null() {
                        condition["timezone"] = timezone.clone();
                    }
                    let (original, converted, _) = migrate(condition, client);
                    let converted = converted.unwrap();
                    assert_eq!(
                        is_met(&converted, client),
                        original.is_active(),
                        "{original:?} became {converted}"
                    );
                }
            }
        }
    }

    #[test]
    fn formats() {
        let weekday = json!({"type": "Weekday", "weekdays": ["Monday"], "client": "Official"});
        let side_story = json!({"type": "OnSideStory"});
        let always = json!({"type": "Always"});
        for (condition, expected) in [
            (always.clone(), None),
            (json!({"type": "Time"}), None),
            (
                weekday.clone(),
                Some(json!({"weekdays": ["Mon"], "timezone": "Game"})),
            ),
            (
                json!({"type": "Weekday", "weekdays": ["Mon"], "timezone": "YoStarEN"}),
                Some(json!({"weekdays": ["Mon"], "timezone": -11})),
            ),
            // `timezone: Official` was UTC+4 instead of the server time.
            (
                json!({"type": "Time", "start": "16:00", "timezone": "Official"}),
                Some(json!({"time_from": "16:00:00", "timezone": 4})),
            ),
            (
                json!({"type": "DateTime", "start": "2026-12-24T16:00:00"}),
                Some(json!({"date_from": "2026-12-24T16:00:00", "timezone": "Local"})),
            ),
            (
                json!({"type": "Combined", "conditions": [weekday, always, side_story]}),
                Some(
                    json!({"all": [{"weekdays": ["Mon"], "timezone": "Game"}, {"on_side_story": true}]}),
                ),
            ),
            (
                json!({"type": "Or", "conditions": [weekday, side_story]}),
                Some(
                    json!({"any": [{"weekdays": ["Mon"], "timezone": "Game"}, {"on_side_story": true}]}),
                ),
            ),
            (json!({"type": "Or", "conditions": [weekday, always]}), None),
            (json!({"type": "And", "conditions": [always]}), None),
            (
                json!({"type": "Not", "condition": {"type": "And", "conditions": [side_story]}}),
                Some(json!({"not": {"on_side_story": true}})),
            ),
        ] {
            let (_, converted, notes) = migrate(condition, ClientType::Bilibili);
            assert_eq!(converted, expected);
            assert!(notes.is_empty(), "{notes:?}");
        }
        assert_eq!(migrate(side_story, ClientType::YoStarEN).2.len(), 1);

        let never = Condition::Not {
            condition: Box::new(Condition::Always),
        };
        assert!(convert(&never, ClientType::Official, &mut Vec::new()).is_err());
    }
}
