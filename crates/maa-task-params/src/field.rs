use std::{collections::BTreeMap, path::Path};

use maa_str_ext::ToUtf8String;
use serde::{Deserialize, Deserializer, de::Error as _};
use serde_json::{Map, Value};

use crate::{CopilotEntry, PROFILE_PARAMS, ParadoxEntry, ParadoxList, TaskPath};

pub(crate) trait FieldType: Clone {
    fn into_value(self, _base: &Path) -> maa_str_ext::Result<Self> {
        Ok(self)
    }

    fn merge(&mut self, other: &Self) {
        self.clone_from(other);
    }
}

impl FieldType for String {}
impl FieldType for bool {}
impl FieldType for i32 {}
impl FieldType for crate::Threshold {}
impl<const MIN: i32, const MAX: i32> FieldType for crate::BoundedInt<MIN, MAX> {}
impl FieldType for crate::StartingOperator {}
impl FieldType for crate::AdditionalOperator {}
impl FieldType for crate::ProgressPlan {}

impl FieldType for TaskPath {
    fn into_value(self, base: &Path) -> maa_str_ext::Result<Self> {
        Ok(Self(self.resolve(base).to_utf8_string()?))
    }
}

impl<T: FieldType> FieldType for Vec<T> {
    fn into_value(self, base: &Path) -> maa_str_ext::Result<Self> {
        self.into_iter().map(|v| v.into_value(base)).collect()
    }
}

impl FieldType for CopilotEntry {
    fn into_value(self, base: &Path) -> maa_str_ext::Result<Self> {
        Ok(Self {
            filename: self.filename.into_value(base)?,
            ..self
        })
    }
}

impl FieldType for ParadoxEntry {
    fn into_value(self, base: &Path) -> maa_str_ext::Result<Self> {
        Ok(Self {
            filename: self.filename.into_value(base)?,
            ..self
        })
    }
}

impl FieldType for ParadoxList {
    fn into_value(self, base: &Path) -> maa_str_ext::Result<Self> {
        match self {
            Self::Paths(paths) => paths.into_value(base).map(Self::Paths),
            Self::Entries(entries) => entries.into_value(base).map(Self::Entries),
        }
    }
}

impl<K: Ord + Clone, V: Clone> FieldType for BTreeMap<K, V> {
    fn merge(&mut self, other: &Self) {
        for (key, value) in other {
            self.insert(key.clone(), value.clone());
        }
    }
}

impl FieldType for Map<String, Value> {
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

pub(crate) fn into_value<T: FieldType>(
    field: Option<T>,
    base: &Path,
) -> maa_str_ext::Result<Option<T>> {
    field.map(|value| value.into_value(base)).transpose()
}

pub(crate) fn merge<T: FieldType>(current: &mut Option<T>, other: &Option<T>) {
    if let Some(value) = other {
        match current {
            Some(current) => current.merge(value),
            None => *current = Some(value.clone()),
        }
    }
}

fn excluded_inputs<'a>(fields: &'a [&'static str]) -> impl Iterator<Item = &'static str> + 'a {
    PROFILE_PARAMS.into_iter().chain(fields.iter().copied())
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
    fields: &[&'static str],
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
pub(crate) fn input_keys(schema: &mut schemars::Schema, fields: &[&'static str]) {
    let object = schema.ensure_object();
    for name in excluded_inputs(fields) {
        object["properties"][name] = false.into();
    }
}
