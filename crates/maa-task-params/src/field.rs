use std::{collections::BTreeMap, path::Path};

use maa_str_ext::ToUtf8String;
use serde::{Deserialize, Deserializer, de::Error as _};
use serde_json::{Map, Value};

use crate::{CopilotEntry, PROFILE_PARAMS, ParadoxEntry, ParadoxList, TaskPath};

pub(crate) trait FieldType: Clone {
    fn merge(&mut self, other: &Self) {
        self.clone_from(other);
    }
}

impl<T: crate::InputSpec + Clone> FieldType for T {}
impl<T: Clone> FieldType for Vec<T> {}
impl FieldType for ParadoxList {}

pub(crate) trait ResolvePaths: Sized {
    fn resolve_paths(self, base: &Path) -> maa_str_ext::Result<Self>;
}

impl ResolvePaths for TaskPath {
    fn resolve_paths(self, base: &Path) -> maa_str_ext::Result<Self> {
        Ok(Self(self.resolve(base).to_utf8_string()?))
    }
}

impl<T: ResolvePaths> ResolvePaths for Vec<T> {
    fn resolve_paths(self, base: &Path) -> maa_str_ext::Result<Self> {
        self.into_iter().map(|v| v.resolve_paths(base)).collect()
    }
}

impl ResolvePaths for CopilotEntry {
    fn resolve_paths(self, base: &Path) -> maa_str_ext::Result<Self> {
        Ok(Self {
            filename: self.filename.resolve_paths(base)?,
            ..self
        })
    }
}

impl ResolvePaths for ParadoxEntry {
    fn resolve_paths(self, base: &Path) -> maa_str_ext::Result<Self> {
        Ok(Self {
            filename: self.filename.resolve_paths(base)?,
            ..self
        })
    }
}

impl ResolvePaths for ParadoxList {
    fn resolve_paths(self, base: &Path) -> maa_str_ext::Result<Self> {
        match self {
            Self::Paths(paths) => paths.resolve_paths(base).map(Self::Paths),
            Self::Entries(entries) => entries.resolve_paths(base).map(Self::Entries),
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
