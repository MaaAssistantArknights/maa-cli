use maa_task_params::{InputType, ParamsTemplate};
use maa_types::TaskType;
use serde_json::Value;

/// The type of a parameter in MaaCore.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bool,
    Int,
    String,
    Object,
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
    ("drops", Kind::Object),
    ("DrGrandet", Kind::Bool),
];

/// Returns the parameters that the type of task does not have.
///
/// Fails if a parameter has the wrong type. MaaCore would use its default instead, for example
/// fight without a limit if `times` is a string.
///
/// Only `Fight` is checked so far.
pub(super) fn check(kind: TaskType, template: &ParamsTemplate) -> Result<Vec<String>, String> {
    if kind != TaskType::Fight {
        return Ok(Vec::new());
    }
    let params = template.params().iter();
    let params = params.map(|(name, value)| (name.as_str(), Kind::of_value(value)));
    let inputs = template.inputs();
    let inputs = inputs.map(|(name, input)| (name, Kind::of_input(input.answer_type())));

    let mut unknown = Vec::new();
    for (name, actual) in params.chain(inputs) {
        match FIGHT.iter().find(|(known, _)| *known == name) {
            Some((_, expected)) if actual == Some(*expected) => {}
            Some((_, expected)) => return Err(format!("`{name}` must be {}", expected.describe())),
            None => unknown.push(name.to_owned()),
        }
    }
    Ok(unknown)
}

impl Kind {
    fn of_value(value: &Value) -> Option<Self> {
        match value {
            Value::Bool(_) => Some(Self::Bool),
            Value::Number(number) if !number.is_f64() => Some(Self::Int),
            Value::String(_) => Some(Self::String),
            Value::Object(_) => Some(Self::Object),
            _ => None,
        }
    }

    fn of_input(answer: InputType) -> Option<Self> {
        match answer {
            InputType::Bool => Some(Self::Bool),
            InputType::Int => Some(Self::Int),
            InputType::String => Some(Self::String),
            InputType::Float => None,
        }
    }

    fn describe(self) -> &'static str {
        match self {
            Self::Bool => "a bool",
            Self::Int => "an integer",
            Self::String => "a string",
            Self::Object => "an object",
        }
    }
}
