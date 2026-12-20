pub use maa_json_ext::MapOps;

use crate::{Outcome, value::MAAValueTemplate};

/// Type alias for the underlying map structure.
///
/// Uses [`IndexMap`](indexmap::IndexMap) to maintain insertion order.
pub type Map<K, V> = indexmap::IndexMap<K, V>;

/// A convenience type alias for a map with string keys.
pub type StringMap<V> = Map<String, V>;

impl MapOps for MAAValueTemplate {
    type Map = StringMap<MAAValueTemplate>;

    fn get(&self, key: &str) -> Option<&Self> {
        self.as_map().and_then(|m| m.get(key))
    }

    fn get_mut(&mut self, key: &str) -> Option<&mut Self> {
        self.as_mut_map().and_then(|m| m.get_mut(key))
    }

    fn insert(&mut self, key: impl Into<String>, value: Self) {
        self.as_mut_map()
            .expect("value is not an object")
            .insert(key.into(), value);
    }

    fn as_map(&self) -> Option<&Self::Map> {
        match self {
            Self::Object(obj) => Some(obj),
            _ => None,
        }
    }

    fn as_mut_map(&mut self) -> Option<&mut Self::Map> {
        match self {
            Self::Object(obj) => Some(obj),
            _ => None,
        }
    }

    fn into_map(self) -> Outcome<Self::Map, Self> {
        match self {
            Self::Object(obj) => Outcome::Value(obj),
            _ => Outcome::Original(self),
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::convert::AsPrimitive;

    #[test]
    fn template_fields() {
        let mut template = MAAValueTemplate::default();
        template.insert("key", 100.into());
        assert_eq!(template.get("key").and_then(AsPrimitive::as_int), Some(100));
        assert_eq!(template.get_typed::<i32>("key"), Some(100));
        assert_eq!(template.get_or::<i32>("key", 999), 100);
        assert!(matches!(template.into_map(), Outcome::Value(map) if map.len() == 1));
    }
}
