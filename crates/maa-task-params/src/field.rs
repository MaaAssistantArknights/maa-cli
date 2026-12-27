use std::collections::BTreeMap;

use maa_types::TaskType;
use serde::{Deserialize, Deserializer, de::Error as _};
use serde_json::{Map, Number, Value};

use crate::{InputType, PROFILE_PARAMS, ParamsTemplate, fields};

/// The value types checked before a task's inputs have been answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bool,
    Int,
    Number,
    String,
    Ints,
    Strings,
    IntMap,
    Array,
    Object,
}

pub(crate) trait FieldType {
    const KIND: Kind;
}

macro_rules! field_types {
    ($($ty:ty => $kind:ident),* $(,)?) => {
        $(impl FieldType for $ty {
            const KIND: Kind = Kind::$kind;
        })*
    };
}

field_types! {
    bool => Bool,
    i64 => Int,
    Number => Number,
    String => String,
    Vec<i64> => Ints,
    Vec<String> => Strings,
    BTreeMap<String, i64> => IntMap,
    Vec<Value> => Array,
    Map<String, Value> => Object,
}

pub(crate) struct Field {
    pub name: &'static str,
    pub kind: Kind,
    pub input: bool,
}

impl Field {
    pub const fn new<T: FieldType>(name: &'static str, input: bool) -> Self {
        Self {
            name,
            kind: T::KIND,
            input,
        }
    }
}

fn excluded_inputs(fields: &[Field]) -> impl Iterator<Item = &'static str> + '_ {
    PROFILE_PARAMS
        .into_iter()
        .chain(fields.iter().filter(|f| !f.input).map(|f| f.name))
}

pub(crate) fn extra_params<'de, D: Deserializer<'de>>(
    de: D,
) -> Result<Map<String, Value>, D::Error> {
    let extra = Map::deserialize(de)?;
    if let Some(name) = PROFILE_PARAMS
        .into_iter()
        .find(|key| extra.contains_key(*key))
    {
        return Err(D::Error::custom(format!("`{name}` is set by the profile")));
    }
    if let Some((name, _)) = extra.iter().find(|(_, v)| v.is_null()) {
        return Err(D::Error::custom(format!("`{name}`: null is not supported")));
    }
    Ok(extra)
}

pub(crate) fn extra_inputs<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    de: D,
    fields: &[Field],
) -> Result<BTreeMap<String, T>, D::Error> {
    let extra: BTreeMap<String, T> =
        serde_path_to_error::deserialize(de).map_err(D::Error::custom)?;
    if let Some(name) = excluded_inputs(fields).find(|key| extra.contains_key(*key)) {
        if PROFILE_PARAMS.contains(&name) {
            return Err(D::Error::custom(format!("`{name}` is set by the profile")));
        }
        return Err(D::Error::custom(format!("`{name}` cannot be an input")));
    }
    Ok(extra)
}

#[cfg(feature = "schema")]
pub(crate) fn parameter_keys(schema: &mut schemars::Schema) {
    let object = schema.ensure_object();
    for key in PROFILE_PARAMS {
        object["properties"][key] = false.into();
    }
    object.insert(
        "additionalProperties".into(),
        serde_json::json!({ "not": { "type": "null" } }),
    );
}

#[cfg(feature = "schema")]
pub(crate) fn input_keys(schema: &mut schemars::Schema, fields: &[Field]) {
    let object = schema.ensure_object();
    for name in excluded_inputs(fields) {
        object["properties"][name] = false.into();
    }
}

/// Returns the fields that a task file can set, excluding those supplied by the profile.
pub fn known(kind: TaskType) -> impl Iterator<Item = (&'static str, Kind)> {
    fields(kind).iter().map(|field| (field.name, field.kind))
}

/// Checks the literals and the answer types before asking questions.
///
/// Returns unknown names so the caller can warn about them and forward their values.
///
/// # Errors
///
/// Returns an error for a reserved field, a wrong value type or an unsupported input.
pub fn check(kind: TaskType, template: &ParamsTemplate) -> Result<Vec<String>, String> {
    let mut unknown = Vec::new();
    let mut check_field = |name: &str, valid: &dyn Fn(&Field) -> bool| {
        if PROFILE_PARAMS.contains(&name) {
            return Err(format!("`{name}` is set by the profile"));
        }
        match fields(kind).iter().find(|field| field.name == name) {
            Some(field) if valid(field) => {}
            Some(field) => return Err(format!("`{name}` must be {}", field.kind.describe())),
            None => unknown.push(name.to_owned()),
        }
        Ok(())
    };
    for (name, value) in template.params() {
        check_field(name, &|field| field.kind.accepts(value))?;
    }
    for (name, input) in template.inputs() {
        check_field(name, &|field| {
            field.input && field.kind.answers().contains(&input.answer_type())
        })?;
    }
    Ok(unknown)
}

impl Kind {
    pub(crate) fn accepts(self, value: &Value) -> bool {
        match (self, value) {
            (Self::Bool, Value::Bool(_))
            | (Self::Number, Value::Number(_))
            | (Self::String, Value::String(_))
            | (Self::Array, Value::Array(_))
            | (Self::Object, Value::Object(_)) => true,
            (Self::Int, Value::Number(number)) => number.is_i64(),
            (Self::Ints, Value::Array(items)) => items.iter().all(Value::is_i64),
            (Self::Strings, Value::Array(items)) => items.iter().all(Value::is_string),
            (Self::IntMap, Value::Object(map)) => map.values().all(Value::is_i64),
            _ => false,
        }
    }

    /// Returns the kinds of answers that can supply this type.
    pub const fn answers(self) -> &'static [InputType] {
        match self {
            Self::Bool => &[InputType::Bool],
            Self::Int => &[InputType::Int],
            Self::Number => &[InputType::Int, InputType::Float],
            Self::String => &[InputType::String],
            Self::Ints | Self::Strings | Self::IntMap | Self::Array | Self::Object => &[],
        }
    }

    pub(crate) fn describe(self) -> &'static str {
        match self {
            Self::Bool => "a bool",
            Self::Int => "an integer",
            Self::Number => "a number",
            Self::String => "a string",
            Self::Ints => "an array of integers",
            Self::Strings => "an array of strings",
            Self::IntMap => "an object with integers",
            Self::Array => "an array",
            Self::Object => "an object",
        }
    }
}
