use std::collections::BTreeMap;

use maa_types::TaskType;
use serde::{Deserialize, Deserializer, de::Error as _};
use serde_json::{Map, Number, Value};

use crate::{InputType, PROFILE_PARAMS, fields};

/// The type of a parameter.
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

pub(crate) trait FieldType: Clone {
    const KIND: Kind;

    fn merge(&mut self, other: &Self) {
        self.clone_from(other);
    }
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
    Vec<Value> => Array,
}

impl FieldType for BTreeMap<String, i64> {
    const KIND: Kind = Kind::IntMap;

    fn merge(&mut self, other: &Self) {
        self.extend(other.iter().map(|(key, value)| (key.clone(), *value)));
    }
}

impl FieldType for Map<String, Value> {
    const KIND: Kind = Kind::Object;

    fn merge(&mut self, other: &Self) {
        for (name, value) in other {
            match (self.get_mut(name), value) {
                (Some(Value::Object(current)), Value::Object(new)) => current.merge(new),
                _ => {
                    self.insert(name.clone(), value.clone());
                }
            }
        }
    }
}

pub(crate) fn merge<T: FieldType>(current: &mut Option<T>, other: &Option<T>) {
    if let Some(value) = other {
        match current {
            Some(current) => current.merge(value),
            None => *current = Some(value.clone()),
        }
    }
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

impl Kind {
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
}
