use std::borrow::Borrow;

use crate::{
    Outcome,
    convert::TryAs,
    value::{MAAValueTemplate, Value},
};

/// Type alias for the underlying map structure.
///
/// Uses [`IndexMap`](indexmap::IndexMap) to maintain insertion order.
pub type Map<K, V> = indexmap::IndexMap<K, V>;

/// A convenience type alias for a map with string keys.
pub type StringMap<V> = Map<String, V>;

/// Trait for map-like operations on values.
///
/// Provides methods for accessing and manipulating map-like structures.
pub trait MapOps: Sized + Clone {
    /// Object storage for this value type.
    type Map: IntoIterator<Item = (String, Self)>;

    /// Returns a reference to the inner map if this value is map-like.
    ///
    /// Returns `None` if the value is not map-like.
    fn as_map(&self) -> Option<&Self::Map>;

    /// Returns a mutable reference to the inner map if this value is map-like.
    ///
    /// Returns `None` if the value is not map-like.
    fn as_mut_map(&mut self) -> Option<&mut Self::Map>;

    /// Consumes the value and returns the inner map if this value is map-like.
    ///
    /// Returns back if the value is not map-like.
    fn into_map(self) -> Outcome<Self::Map, Self>;

    /// Returns a reference to the value associated with the given key.
    ///
    /// Returns `None` if the key is not found or if the value is not map-like.
    fn get(&self, key: &str) -> Option<&Self>;

    /// Returns a mutable reference to the value associated with the given key.
    ///
    /// Returns `None` if the key is not found or if the value is not map-like.
    fn get_mut(&mut self, key: &str) -> Option<&mut Self>;

    /// Gets a typed value from the map by key.
    ///
    /// This method retrieves a value and attempts to convert it to the specified type
    /// using [`TryAs::try_as`].
    ///
    /// Returns `None` if the key is not found, the value is not map-like,
    /// or the type conversion fails.
    fn get_typed<'a, T>(&'a self, key: &str) -> Option<T>
    where
        Self: TryAs<'a, T>,
    {
        self.get(key).and_then(TryAs::try_as)
    }

    /// Gets a typed value from the map by key, returning a default if not found.
    ///
    /// This is a convenience method that combines [`MapOps::get_typed`] with a default value.
    /// If the key doesn't exist, the value is not map-like, or the type conversion fails,
    /// the provided default is returned.
    fn get_or<'a, T>(&'a self, key: &str, default: T) -> T
    where
        Self: TryAs<'a, T>,
    {
        self.get_typed(key).unwrap_or(default)
    }

    /// Inserts a key-value pair into the map.
    ///
    /// # Panics
    ///
    /// Panics if the value is not map-like.
    fn insert(&mut self, key: impl Into<String>, value: Self);

    /// Inserts a key-value pair into the map if the value is `Some`.
    ///
    /// If the value is `None`, this method does nothing.
    ///
    /// # Panics
    ///
    /// Panics if the value is `Some` and `self` is not map-like.
    fn maybe_insert(&mut self, key: impl Into<String>, value: Option<Self>) {
        if let Some(value) = value {
            self.insert(key, value);
        }
    }

    /// Merges an owned value into `self`, consuming `other`.
    ///
    /// This method modifies `self` in place, taking ownership of `other`.
    ///
    /// # Behavior
    ///
    /// - **Map-like values**: Recursively merges key-value pairs. If a key exists in both:
    ///   - If both values are map-like, they are recursively merged.
    ///   - Otherwise, the value from `other` replaces the value in `self`.
    ///   - Keys that only exist in `other` are added to `self`.
    /// - **Non-map-like values**: The value in `self` is completely replaced by `other`.
    ///
    /// # Performance
    ///
    /// This is the most efficient merge variant as it consumes `other` and moves values
    /// instead of cloning them.
    ///
    /// See also: [`Self::merge_from`] for borrowed variant, [`Self::join`] for non-mutating
    /// variant.
    fn merge(&mut self, other: Self) {
        if self.as_map().is_some() {
            match other.into_map() {
                Outcome::Value(other) => {
                    for (key, value) in other {
                        if let Some(self_value) = self.get_mut(&key) {
                            self_value.merge(value);
                        } else {
                            self.insert(key, value);
                        }
                    }
                }
                Outcome::Original(other) => *self = other,
            }
        } else {
            *self = other;
        }
    }

    /// Fills missing keys recursively, keeping existing values on conflicts.
    ///
    /// If either value is not map-like, `self` is unchanged.
    fn merge_defaults(&mut self, defaults: Self) {
        let (Some(_), Outcome::Value(defaults)) = (self.as_mut_map(), defaults.into_map()) else {
            return;
        };
        for (key, default) in defaults {
            if let Some(value) = self.get_mut(&key) {
                value.merge_defaults(default);
            } else {
                self.insert(key, default);
            }
        }
    }

    /// Merges a borrowed value into `self`, cloning values from `other` as needed.
    ///
    /// This method borrows `other` and merges it into `self`, modifying `self` in place.
    /// Values from `other` are cloned when inserted into `self`.
    ///
    /// # Behavior
    ///
    /// - **Map-like values**: Recursively merges key-value pairs. If a key exists in both:
    ///   - If both values are map-like, they are recursively merged.
    ///   - Otherwise, the value from `other` replaces the value in `self`.
    ///   - Keys that only exist in `other` are added to `self`.
    /// - **Non-map-like values**: The value in `self` is completely replaced by a clone of `other`.
    ///
    /// # Performance
    ///
    /// This variant clones values from `other`, making it less efficient than [`Self::merge`].
    /// Use this when you need to keep `other` after the merge.
    ///
    /// See also: [`Self::merge`] for owned variant, [`Self::join`] for non-mutating variant.
    fn merge_from(&mut self, other: &Self);

    /// Creates a new value by merging `other` into a clone of `self`.
    ///
    /// This is a non-mutating variant of merge operations. It clones `self`, merges `other`
    /// into the clone, and returns the result. Neither `self` nor `other` is modified.
    ///
    /// # Behavior
    ///
    /// - **Map-like values**: Recursively merges key-value pairs. If a key exists in both:
    ///   - If both values are map-like, they are recursively merged.
    ///   - Otherwise, the value from `other` replaces the value from `self` in the result.
    ///   - Keys that only exist in either are included in the result.
    /// - **Non-map-like values**: Returns a clone of `other`.
    ///
    /// # Examples
    ///
    /// ```
    /// use maa_value::prelude::*;
    ///
    /// let base = object!("a" => 1, "b" => 2);
    /// let update = object!("b" => 3, "c" => 4);
    ///
    /// // With an owned value
    /// let result1 = base.join(update);
    /// assert_eq!(result1, object!("a" => 1, "b" => 3, "c" => 4));
    ///
    /// // With a borrowed value
    /// let update2 = object!("b" => 5, "d" => 6);
    /// let result2 = base.join(&update2);
    /// assert_eq!(result2, object!("a" => 1, "b" => 5, "d" => 6));
    /// assert_eq!(update2, object!("b" => 5, "d" => 6)); // update2 unchanged
    ///
    /// // base is always unchanged
    /// assert_eq!(base, object!("a" => 1, "b" => 2));
    /// ```
    ///
    /// See also: [`Self::merge`] for consuming variant, [`Self::merge_from`] for borrowed variant.
    fn join(&self, other: impl Borrow<Self>) -> Self {
        let mut result = self.clone();
        result.merge_from(other.borrow());
        result
    }
}

macro_rules! impl_map_ops {
    ($type_name:ident, $object:ty) => {
        impl MapOps for $type_name {
            type Map = $object;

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

            fn merge_from(&mut self, other: &Self) {
                match (self.as_mut_map(), other.as_map()) {
                    (Some(self_map), Some(other_map)) => {
                        for (key, value) in other_map {
                            if let Some(self_value) = self_map.get_mut(key) {
                                self_value.merge_from(value);
                            } else {
                                self_map.insert(key.clone(), value.clone());
                            }
                        }
                    }
                    _ => {
                        *self = other.clone();
                    }
                }
            }

            fn as_map(&self) -> Option<&Self::Map> {
                match self {
                    $type_name::Object(obj) => Some(obj),
                    _ => None,
                }
            }

            fn as_mut_map(&mut self) -> Option<&mut Self::Map> {
                match self {
                    $type_name::Object(obj) => Some(obj),
                    _ => None,
                }
            }

            fn into_map(self) -> Outcome<Self::Map, Self> {
                match self {
                    $type_name::Object(obj) => Outcome::Value(obj),
                    _ => Outcome::Original(self),
                }
            }
        }
    };
}

impl_map_ops!(Value, serde_json::Map<String, Value>);
impl_map_ops!(MAAValueTemplate, StringMap<MAAValueTemplate>);

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_value_macro::{object, template};

    use super::*;
    use crate::convert::AsPrimitive;

    #[test]
    fn get() {
        use crate::primitive::{Float, Int};

        let value = object!("int" => 1, "string" => "hello");

        // Test get with existing keys
        assert_eq!(value.get("int").unwrap().as_i64().unwrap(), 1);
        assert_eq!(value.get("string").unwrap().as_str().unwrap(), "hello");

        // Test get with non-existent key
        assert_eq!(value.get("missing"), None);

        // Test get on non-map value
        assert_eq!(Value::from(1).get("int"), None);

        // Test get_or - returns value when exists
        assert_eq!(value.get_or("int", 2), 1);

        // Test get_or - returns default when missing or wrong type
        assert_eq!(value.get_or::<Float>("int", 2.0), 2.0);
        assert_eq!(value.get_or::<Int>("missing", 999), 999);

        // Test get_mut
        let mut value = object!("int" => 1);
        *value.get_mut("int").unwrap() = 2.into();
        assert_eq!(value.get("int").unwrap().as_i64().unwrap(), 2);

        // Test get_mut with non-existent key
        assert_eq!(value.get_mut("missing"), None);

        // Test get_mut on non-map value
        assert_eq!(Value::from(1).get_mut("int"), None);

        // Test with MAAValueTemplate
        let template = template!("key" => 100);
        assert_eq!(template.get("key").unwrap().as_int().unwrap(), 100);
        assert_eq!(template.get_or::<Int>("key", 999), 100);
    }

    #[test]
    fn insert() {
        // Test insert into map
        let mut value = object!();
        assert_eq!(value.get("int"), None);
        value.insert("int", 1.into());
        assert_eq!(value.get("int").unwrap().as_i64().unwrap(), 1);

        // Test insert overwrites existing value
        value.insert("int", 2.into());
        assert_eq!(value.get("int").unwrap().as_i64().unwrap(), 2);
    }

    #[test]
    #[should_panic(expected = "value is not an object")]
    fn insert_panics_on_non_map() {
        let mut non_map = Value::from(42);
        non_map.insert("key", 1.into());
    }

    #[test]
    #[should_panic(expected = "value is not an object")]
    fn maybe_insert_panics_on_non_map() {
        let mut non_map = Value::from(42);
        non_map.maybe_insert("key", Some(1.into()));
    }

    #[test]
    fn maybe_insert() {
        let mut value = object!();
        assert_eq!(value.get("int"), None);

        // Test maybe_insert with Some inserts
        value.maybe_insert("int", Some(1.into()));
        assert_eq!(value.get("int").unwrap().as_i64().unwrap(), 1);

        // Test maybe_insert with None does nothing
        value.maybe_insert("float", None::<Value>);
        assert_eq!(value.get("float"), None);

        // Test maybe_insert doesn't remove when None
        value.maybe_insert("int", None::<Value>);
        assert_eq!(value.get("int").unwrap().as_i64().unwrap(), 1); // Still there
    }

    #[test]
    fn typed_json_numbers_must_fit_the_v1_type() {
        let object = object!("large" => u64::MAX, "float" => f64::MAX, "int" => 1, "one" => 1.0);
        assert_eq!(object.get_typed::<i32>("large"), None);
        assert_eq!(object.get_typed::<f32>("float"), None);
        assert_eq!(object.get_typed::<i32>("one"), None);
        assert_eq!(object.get_typed::<f32>("int"), None);
    }

    #[test]
    fn get_typed() {
        use crate::primitive::{Float, Int};

        let value = object!(
            "int" => 42,
            "float" => 2.14,
            "string" => "hello"
        );

        // Test successful type conversions
        assert_eq!(value.get_typed::<Int>("int"), Some(42));
        assert_eq!(value.get_typed::<Float>("float"), Some(2.14));
        assert_eq!(value.get_typed::<&str>("string"), Some("hello"));

        // Test type mismatch returns None
        assert_eq!(value.get_typed::<Float>("int"), None);
        assert_eq!(value.get_typed::<Int>("string"), None);

        // Test non-existent key returns None
        assert_eq!(value.get_typed::<Int>("nonexistent"), None);

        // Test on non-map value returns None
        let non_map = Value::from(1);
        assert_eq!(non_map.get_typed::<Int>("int"), None);

        // Test with MAAValueTemplate
        let template = template!("int" => 42, "float" => 2.14, "string" => "hello");
        assert_eq!(template.get_typed::<Int>("int"), Some(42));
    }

    #[test]
    fn into_map() {
        use crate::Outcome;

        // Test with map - extracts owned map
        let map_value = object!("key1" => 1, "key2" => 2);
        match map_value.into_map() {
            Outcome::Value(map) => {
                assert_eq!(map.len(), 2);
                assert!(map.contains_key("key1"));
                assert!(map.contains_key("key2"));
            }
            Outcome::Original(_) => panic!("Expected Value, got Original"),
        }

        // Test with empty map
        let empty = object!();
        match empty.into_map() {
            Outcome::Value(map) => {
                assert_eq!(map.len(), 0);
            }
            Outcome::Original(_) => panic!("Expected Value, got Original"),
        }

        // Test with non-map value - returns original
        let non_map = Value::from(42);
        match non_map.clone().into_map() {
            Outcome::Value(_) => panic!("Expected Original, got Value"),
            Outcome::Original(val) => {
                assert_eq!(val, non_map);
            }
        }

        // Test with array - returns original
        let array_val = Value::from([1, 2, 3]);
        match array_val.clone().into_map() {
            Outcome::Value(_) => panic!("Expected Original, got Value"),
            Outcome::Original(val) => {
                assert_eq!(val, array_val);
            }
        }

        // Test with MAAValueTemplate
        let template = template!("key" => "value");
        match template.into_map() {
            Outcome::Value(map) => {
                assert_eq!(map.len(), 1);
            }
            Outcome::Original(_) => panic!("Expected Value, got Original"),
        }
    }

    #[test]
    fn as_map() {
        // Test with object value
        let obj = object!("key1" => "value1", "key2" => "value2");
        let map = obj.as_map().unwrap();
        assert_eq!(map.len(), 2);
        assert!(map.contains_key("key1"));
        assert!(map.contains_key("key2"));

        // Test with empty object
        let empty_obj = object!();
        let empty_map = empty_obj.as_map().unwrap();
        assert_eq!(empty_map.len(), 0);

        // Test with non-object values (should return None)
        assert_eq!(Value::from(true).as_map(), None);
        assert_eq!(Value::from(42).as_map(), None);
        assert_eq!(Value::from(2.14).as_map(), None);
        assert_eq!(Value::from("string").as_map(), None);
        assert_eq!(Value::from([1, 2]).as_map(), None);
    }

    #[test]
    fn as_mut_map() {
        // Test with object value - read access
        let mut obj = object!("key" => "value");
        let map = obj.as_mut_map().unwrap();
        assert_eq!(map.len(), 1);
        assert!(map.contains_key("key"));

        // Test with object value - modify existing entry
        let map = obj.as_mut_map().unwrap();
        map.insert("key".to_string(), "new_value".into());
        assert_eq!(obj.get("key").unwrap().as_str(), Some("new_value"));

        // Test with object value - insert new entry
        let map = obj.as_mut_map().unwrap();
        map.insert("key2".to_string(), 42.into());
        assert_eq!(obj.get("key2").unwrap().as_i64(), Some(42));

        // Test with object value - remove entry
        let map = obj.as_mut_map().unwrap();
        map.swap_remove("key");
        assert!(obj.get("key").is_none());

        // Test with empty object
        let mut empty_obj = object!();
        let map = empty_obj.as_mut_map().unwrap();
        map.insert("new_key".to_string(), "value".into());
        assert_eq!(empty_obj.get("new_key").unwrap().as_str(), Some("value"));

        // Test with non-object values (should return None)
        assert_eq!(Value::from(true).as_mut_map(), None);
        assert_eq!(Value::from(42).as_mut_map(), None);
        assert_eq!(Value::from("string").as_mut_map(), None);
        assert_eq!(Value::from([1, 2]).as_mut_map(), None);
    }

    mod merge {
        use super::*;

        #[test]
        fn merge_owned_objects() {
            let mut base = object!(
                "bool" => true,
                "int" => 1,
                "float" => 1.0,
                "string" => "string",
                "array" => [1, 2],
                "object" => object!(
                    "key1" => "value1",
                    "key2" => "value2",
                ),
            );

            let update = object!(
                "bool" => false,
                "int" => 2,
                "array" => [3, 4],
                "object" => object!(
                    "key2" => "value2_2",
                    "key3" => "value3",
                ),
            );

            base.merge(update);

            assert_eq!(
                base,
                object!(
                    "bool" => false,
                    "int" => 2,
                    "float" => 1.0,
                    "string" => "string",
                    "array" => [3, 4], // array will be replaced instead of merged
                    "object" => object!(
                        "key1" => "value1",
                        "key2" => "value2_2",
                        "key3" => "value3",
                    ),
                ),
            );
        }

        #[test]
        fn merge_defaults() {
            let mut value = object!("nested" => object!("a" => 0));
            value.merge_defaults(object!("nested" => object!("a" => 1, "b" => 2)));
            assert_eq!(value, object!("nested" => object!("a" => 0, "b" => 2)));
        }

        #[test]
        fn merge_owned_primitives() {
            let mut base = Value::from(1);
            base.merge(Value::from(2));
            assert_eq!(base, Value::from(2));

            let mut base = Value::from("hello");
            base.merge(Value::from("world"));
            assert_eq!(base, Value::from("world"));
        }

        #[test]
        fn merge_owned_deep_nesting() {
            let mut base = object!(
                "level1" => object!(
                    "level2" => object!(
                        "key" => "original",
                    ),
                ),
            );

            let update = object!(
                "level1" => object!(
                    "level2" => object!(
                        "key" => "updated",
                        "new_key" => "added",
                    ),
                ),
            );

            base.merge(update);

            assert_eq!(
                base,
                object!(
                    "level1" => object!(
                        "level2" => object!(
                            "key" => "updated",
                            "new_key" => "added",
                        ),
                    ),
                ),
            );
        }

        #[test]
        fn merge_from_objects() {
            let mut base = object!(
                "a" => 1,
                "b" => 2,
            );

            let update = object!(
                "b" => 3,
                "c" => 4,
            );

            base.merge_from(&update);

            assert_eq!(base, object!("a" => 1, "b" => 3, "c" => 4));
            // Ensure update is unchanged
            assert_eq!(update, object!("b" => 3, "c" => 4));
        }

        #[test]
        fn merge_from_primitives() {
            let mut base = Value::from(1);
            let update = Value::from(2);

            base.merge_from(&update);

            assert_eq!(base, Value::from(2));
            assert_eq!(update, Value::from(2)); // update unchanged
        }

        #[test]
        fn merge_from_mixed_types() {
            let mut base = Value::from(1);
            let update = object!("key" => "value");

            base.merge_from(&update);

            // Base should be completely replaced
            assert_eq!(base, object!("key" => "value"));
            assert_eq!(update, object!("key" => "value")); // update unchanged
        }

        #[test]
        fn join_with_owned() {
            let base = object!("a" => 1, "b" => 2);
            let update = object!("b" => 3, "c" => 4);

            let result = base.join(update);

            assert_eq!(result, object!("a" => 1, "b" => 3, "c" => 4));
            // Base should be unchanged
            assert_eq!(base, object!("a" => 1, "b" => 2));
        }

        #[test]
        fn join_with_borrowed() {
            let base = object!("a" => 1, "b" => 2);
            let update = object!("b" => 3, "c" => 4);

            let result = base.join(&update);

            assert_eq!(result, object!("a" => 1, "b" => 3, "c" => 4));
            // Both should be unchanged
            assert_eq!(base, object!("a" => 1, "b" => 2));
            assert_eq!(update, object!("b" => 3, "c" => 4));
        }

        #[test]
        fn join_complex_nested() {
            let base = object!(
                "bool" => true,
                "int" => 1,
                "float" => 1.0,
                "string" => "string",
                "array" => [1, 2],
                "object" => object!(
                    "key1" => "value1",
                    "key2" => "value2",
                ),
            );

            let update = object!(
                "bool" => false,
                "int" => 2,
                "array" => [3, 4],
                "object" => object!(
                    "key2" => "value2_2",
                    "key3" => "value3",
                ),
            );

            assert_eq!(
                base.join(&update),
                object!(
                    "bool" => false,
                    "int" => 2,
                    "float" => 1.0,
                    "string" => "string",
                    "array" => [3, 4],
                    "object" => object!(
                        "key1" => "value1",
                        "key2" => "value2_2",
                        "key3" => "value3",
                    ),
                ),
            );
        }

        #[test]
        fn join_empty_objects() {
            let base = object!();
            let update = object!("a" => 1);

            assert_eq!(base.join(&update), object!("a" => 1));

            let base = object!("a" => 1);
            let update = object!();

            assert_eq!(base.join(&update), object!("a" => 1));
        }

        #[test]
        fn merge_overwrites_different_types() {
            let mut base = object!(
                "key" => "string_value",
            );

            let update = object!(
                "key" => 123,
            );

            base.merge_from(&update);

            assert_eq!(base, object!("key" => 123));
        }

        #[test]
        fn merge_preserves_unmentioned_keys() {
            let mut base = object!(
                "keep1" => "value1",
                "keep2" => "value2",
                "override" => "old",
            );

            let update = object!(
                "override" => "new",
                "add" => "added",
            );

            base.merge_from(&update);

            assert_eq!(
                base,
                object!(
                    "keep1" => "value1",
                    "keep2" => "value2",
                    "override" => "new",
                    "add" => "added",
                ),
            );
        }

        #[test]
        fn merge_three_levels_deep() {
            let mut base = object!(
                "a" => object!(
                    "b" => object!(
                        "c" => 1,
                        "d" => 2,
                    ),
                ),
            );

            let update = object!(
                "a" => object!(
                    "b" => object!(
                        "c" => 999,
                        "e" => 3,
                    ),
                ),
            );

            base.merge_from(&update);

            assert_eq!(
                base,
                object!(
                    "a" => object!(
                        "b" => object!(
                            "c" => 999,
                            "d" => 2,
                            "e" => 3,
                        ),
                    ),
                ),
            );
        }

        #[test]
        fn merge_array_replacement() {
            let mut base = object!(
                "arrays" => object!(
                    "arr1" => [1, 2, 3],
                    "arr2" => ["a", "b"],
                ),
            );

            let update = object!(
                "arrays" => object!(
                    "arr1" => [4, 5],
                ),
            );

            base.merge_from(&update);

            // Arrays should be replaced, not merged
            assert_eq!(
                base,
                object!(
                    "arrays" => object!(
                        "arr1" => [4, 5],
                        "arr2" => ["a", "b"],
                    ),
                ),
            );
        }
    }
}
