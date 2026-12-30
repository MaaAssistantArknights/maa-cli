use std::{collections::BTreeMap, path::Path};

use maa_str_ext::ToUtf8String;
use serde_json::{Map, Value};

use crate::{CopilotEntry, ParadoxEntry, ParadoxList};

pub(crate) trait FieldType: Clone {
    fn merge(&mut self, other: &Self) {
        self.clone_from(other);
    }
}

impl<T: Clone> FieldType for Vec<T> {}
impl FieldType for ParadoxList {}

pub(crate) trait ResolvePaths: Sized {
    fn resolve_paths(self, base: &Path) -> maa_str_ext::Result<Self>;
}

impl ResolvePaths for String {
    fn resolve_paths(self, base: &Path) -> maa_str_ext::Result<Self> {
        if self.is_empty() || Path::new(&self).is_absolute() {
            return Ok(self);
        }
        base.join(self).to_utf8_string()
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
