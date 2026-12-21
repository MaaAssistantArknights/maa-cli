use maa_types::TaskType;
use serde_json::{Map, Value};

/// A parameter whose type MaaCore does not accept. It would silently use its default instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct WrongType {
    pub name: String,
    pub expected: &'static str,
}

#[derive(Clone, Copy)]
enum Kind {
    Bool,
    Int,
    String,
    /// Item ids and quantities.
    Drops,
}

const FIGHT: [(&str, Kind); 10] = [
    ("enable", Kind::Bool),
    ("stage", Kind::String),
    ("medicine", Kind::Int),
    ("medicine_expire_days", Kind::Int),
    ("expiring_medicine", Kind::Int),
    ("stone", Kind::Int),
    ("times", Kind::Int),
    ("series", Kind::Int),
    ("drops", Kind::Drops),
    ("DrGrandet", Kind::Bool),
];

/// Checks the types of known parameters and returns the names of unknown ones.
///
/// Only `Fight` is checked so far.
pub(super) fn check(
    task_type: TaskType,
    params: &Map<String, Value>,
) -> Result<Vec<&str>, WrongType> {
    let known = match task_type {
        TaskType::Fight => &FIGHT,
        _ => return Ok(Vec::new()),
    };
    let mut unknown = Vec::new();
    for (name, value) in params {
        match known.iter().find(|(known, _)| known == name) {
            Some((_, kind)) => kind.check(name, value)?,
            None => unknown.push(name.as_str()),
        }
    }
    Ok(unknown)
}

impl Kind {
    fn check(self, name: &str, value: &Value) -> Result<(), WrongType> {
        let (valid, expected) = match self {
            Self::Bool => (value.is_boolean(), "a bool"),
            Self::Int => (is_int(value), "a 32-bit integer"),
            Self::String => (value.is_string(), "a string"),
            Self::Drops => match value {
                Value::Object(drops) => {
                    for (item, quantity) in drops {
                        Self::Int.check(&format!("{name}.{item}"), quantity)?;
                    }
                    (true, "")
                }
                _ => (false, "an object of item ids and quantities"),
            },
        };
        if valid {
            Ok(())
        } else {
            Err(WrongType {
                name: name.to_owned(),
                expected,
            })
        }
    }
}

fn is_int(value: &Value) -> bool {
    value.as_i64().is_some_and(|n| i32::try_from(n).is_ok())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::json;

    use super::*;

    fn check(task_type: TaskType, params: Value) -> Result<Vec<String>, WrongType> {
        let Value::Object(params) = params else {
            panic!("{params} is not an object");
        };
        super::check(task_type, &params)
            .map(|unknown| unknown.into_iter().map(str::to_owned).collect())
    }

    #[test]
    fn valid_fight_parameters() {
        let params = json!({
            "enable": true,
            "stage": "",
            "medicine": 1,
            "medicine_expire_days": 2,
            "expiring_medicine": 0,
            "stone": 0,
            "times": i32::MAX,
            "series": -1,
            "drops": { "30011": 10 },
            "DrGrandet": false,
        });
        assert_eq!(check(TaskType::Fight, params), Ok(Vec::new()));
    }

    #[test]
    fn wrong_types_of_fight_parameters() {
        for (params, name, expected) in [
            (json!({ "enable": 1 }), "enable", "a bool"),
            (json!({ "stage": 1 }), "stage", "a string"),
            (json!({ "medicine": "1" }), "medicine", "a 32-bit integer"),
            (json!({ "stone": 1.0 }), "stone", "a 32-bit integer"),
            (json!({ "times": 1_u64 << 31 }), "times", "a 32-bit integer"),
            (
                json!({ "drops": ["30011"] }),
                "drops",
                "an object of item ids and quantities",
            ),
            (
                json!({ "drops": { "30011": "1" } }),
                "drops.30011",
                "a 32-bit integer",
            ),
        ] {
            assert_eq!(
                check(TaskType::Fight, params),
                Err(WrongType {
                    name: name.to_owned(),
                    expected
                })
            );
        }
    }

    #[test]
    fn unknown_parameters_are_listed_for_fight_only() {
        let params = json!({ "stage": "1-7", "medicines": "x" });
        assert_eq!(
            check(TaskType::Fight, params.clone()),
            Ok(vec!["medicines".to_owned()])
        );
        assert_eq!(check(TaskType::Mall, params), Ok(Vec::new()));
    }
}
