use serde::Deserialize;
pub use serde_json::Value;

use crate::{
    error::{Error, Result},
    input::MAAInput,
    map::{Map, StringMap},
    primitive::MAAPrimitive,
};

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(untagged)]
pub enum MAAValueTemplate {
    /// An array of values
    Array(Vec<MAAValueTemplate>),
    /// A value that should be queried from user input
    Input(MAAInput),
    /// An optional value
    ///
    /// An optional value will be initialized only if all the dependencies are satisfied.
    /// If one of the dependencies is not exist or the value is not equal to the expected value,
    /// the optional value will be dropped after initialization.
    ///
    /// Note: Circular dependencies will cause error.
    Optional {
        /// A map of dependencies
        ///
        /// Keys are the keys of the dependencies in the same object and values are the expected
        #[serde(alias = "deps")]
        conditions: StringMap<MAAPrimitive>,
        /// Input value query from user when all the dependencies are satisfied
        #[serde(alias = "input", flatten)]
        value: BoxedMAAValueTemplate,
    },
    /// Object is a map of key-value pair
    Object(StringMap<MAAValueTemplate>),
    /// Primitive json types: bool, int, float, string
    Primitive(MAAPrimitive),
}

impl Default for MAAValueTemplate {
    fn default() -> Self {
        Self::Object(StringMap::default())
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(transparent)]
pub struct BoxedMAAValueTemplate(Box<MAAValueTemplate>);

impl<T> From<T> for BoxedMAAValueTemplate
where
    T: Into<MAAValueTemplate>,
{
    fn from(value: T) -> Self {
        Self(Box::new(value.into()))
    }
}

// Keep sibling comparisons in the v1 primitive domain. JSON cannot distinguish NaN and infinities.
enum Field {
    Primitive(MAAPrimitive),
    Json(Value),
}

impl From<Field> for Value {
    fn from(field: Field) -> Self {
        match field {
            Field::Primitive(value) => value.into(),
            Field::Json(value) => value,
        }
    }
}

impl MAAValueTemplate {
    /// Resolves the value by evaluating all user inputs and conditional fields.
    ///
    /// Objects and arrays resolve recursively into JSON. Object keys follow dependency order.
    ///
    /// - **Input**: Queries the user for input and converts the response to a primitive value.
    /// - **Array**: Recursively resolves each element in the array.
    /// - **Object**: Resolves all values in the object while handling optional fields based on
    ///   their conditions. Uses topological sorting (depth-first search) to process fields in
    ///   dependency order, ensuring that conditional dependencies are evaluated before the fields
    ///   that depend on them. Optional fields that don't satisfy their conditions are omitted from
    ///   the result.
    /// - **Optional**: Must be contained within an object. The optional field is only resolved and
    ///   included if all its condition dependencies are satisfied (i.e., the required fields exist
    ///   in the object and match their expected values). Otherwise, it is silently omitted.
    ///
    /// # Nested Optional Behavior
    ///
    /// When an optional field contains an object with its own optional fields, the nested
    /// resolution follows these rules:
    ///
    /// - If the outer optional's conditions are satisfied, the field is included and its value is
    ///   resolved recursively.
    /// - Nested optional fields within are evaluated independently based on their own conditions.
    /// - If all nested optionals are omitted, the result is an empty object (`{}`), not `None`.
    ///
    /// **Example:**
    /// ```
    /// use maa_task_params_v1::prelude::*;
    ///
    /// let value: MAAValueTemplate = serde_json::from_value(serde_json::json!({
    ///     "enabled": true,
    ///     "config": {
    ///         "deps": {"enabled": true},
    ///         "enabled": false,
    ///         "nested_field": {"deps": {"enabled": true}, "default": "omitted"}
    ///     }
    /// }))?;
    /// assert_eq!(value.resolve()?["config"], serde_json::json!({"enabled": false}));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Performance
    ///
    /// For objects with optional fields, this method performs a topological sort using depth-first
    /// search to determine the resolution order. The complexity is O(V + E) where V is the number
    /// of fields and E is the number of dependencies. For typical configuration sizes (dozens to
    /// hundreds of fields), this overhead is negligible. The method is designed for configuration
    /// initialization, not high-frequency runtime operations.
    ///
    /// # Returns
    ///
    /// Returns a [`serde_json::Value`] containing only concrete values (no `Input` or `Optional`
    /// variants).
    ///
    /// # Errors
    ///
    /// Returns an error in the following cases:
    ///
    /// - [`Error::OptionalNotInObject`]: An `Optional` variant is encountered outside of an object
    ///   context.
    /// - [`Error::CircularDependency`]: Circular dependencies are detected among optional fields in
    ///   an object (e.g., field A depends on B, and B depends on A).
    /// - Other errors: Any errors encountered during resolution of nested values are propagated
    ///   upward (e.g., user input errors, type conversion errors).
    ///
    /// # Examples
    ///
    /// ```
    /// use maa_task_params_v1::prelude::*;
    ///
    /// // Resolving a simple template with primitives
    /// let value: MAAValueTemplate = serde_json::from_str(r#"{"key":"value","count":42}"#)?;
    /// let resolved = value.resolve().unwrap();
    /// assert_eq!(resolved.get("key").unwrap().as_str(), Some("value"));
    /// assert_eq!(resolved.get("count").unwrap().as_i64(), Some(42));
    /// # Ok::<(), serde_json::Error>(())
    /// ```
    pub fn resolve(self) -> Result<Value> {
        self.resolve_field().map(Value::from)
    }

    fn resolve_field(self) -> Result<Field> {
        use MAAValueTemplate::*;
        match self {
            Input(v) => Ok(Field::Primitive(v.into_primitive()?)),
            Array(array) => {
                let items = array
                    .into_iter()
                    .map(Self::resolve)
                    .collect::<Result<_>>()?;
                Ok(Field::Json(Value::Array(items)))
            }
            Object(mut map) => {
                enum Mark {
                    Visiting,
                    Visited,
                }

                // Depth-first search to sort the keys
                fn visit<'key>(
                    sorted_keys: &mut Vec<String>,
                    key: &'key str,
                    map: &'key StringMap<MAAValueTemplate>,
                    marks: &mut Map<&'key str, Mark>,
                ) -> Result<()> {
                    match marks.get(key) {
                        Some(Mark::Visited) => return Ok(()),
                        Some(Mark::Visiting) => {
                            return Err(Error::CircularDependency);
                        }
                        _ => {}
                    }

                    match map.get(key) {
                        // If the key is an optional value, visit all the dependencies first
                        Some(Optional { conditions, .. }) => {
                            marks.insert(key, Mark::Visiting);
                            for cond_key in conditions.keys() {
                                visit(sorted_keys, cond_key, map, marks)?;
                            }
                        }
                        // if the key is not exist, return directly
                        None => return Ok(()),
                        _ => {}
                    }

                    marks.insert(key, Mark::Visited);
                    sorted_keys.push(key.to_string());

                    Ok(())
                }

                let mut sorted_keys: Vec<String> = Vec::with_capacity(map.len());
                let mut marks = Map::<&str, Mark>::new();

                for key in map.keys() {
                    visit(&mut sorted_keys, key, &map, &mut marks)?;
                }

                // Initialize all the values with given order and put them into a new map
                let mut initialized = StringMap::with_capacity(map.len());
                for key in sorted_keys {
                    // The DFS emits each key in the map exactly once.
                    let value = map.swap_remove(&key).expect("visited key must exist");
                    let value = if let Optional { conditions, value } = value {
                        let matches = conditions.iter().all(|(dependency, expected)| {
                            match initialized.get(dependency) {
                                Some(Field::Primitive(actual)) => actual == expected,
                                Some(Field::Json(_)) => false,
                                None => {
                                    log::warn!(
                                        "Optional field '{key}' depends on a missing key '{dependency}'. \
                                         This condition is considered unmet and the field will be ignored. \
                                         Please consider fixing this, this would be a hard failure in the future."
                                    );
                                    false
                                }
                            }
                        });
                        if !matches {
                            continue;
                        }
                        *value.0
                    } else {
                        value
                    };
                    initialized.insert(key, value.resolve_field()?);
                }

                Ok(Field::Json(Value::Object(
                    initialized
                        .into_iter()
                        .map(|(key, field)| (key, field.into()))
                        .collect(),
                )))
            }
            Optional { .. } => Err(Error::OptionalNotInObject),
            Primitive(p) => Ok(Field::Primitive(p)),
        }
    }
}

impl<const N: usize, T: Into<MAAValueTemplate>> From<[T; N]> for MAAValueTemplate {
    fn from(value: [T; N]) -> Self {
        Self::Array(value.into_iter().map(|v| v.into()).collect::<Vec<_>>())
    }
}

impl<T: TryInto<MAAValueTemplate>> TryFrom<Vec<T>> for MAAValueTemplate {
    type Error = T::Error;

    fn try_from(value: Vec<T>) -> Result<Self, Self::Error> {
        Ok(Self::Array(
            value
                .into_iter()
                .map(|v| v.try_into())
                .collect::<Result<Vec<_>, _>>()?,
        ))
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::num::NonZero;

    use maa_json_ext::object;

    use super::*;
    use crate::prelude::*;

    fn fields<const N: usize>(entries: [(&str, MAAValueTemplate); N]) -> MAAValueTemplate {
        MAAValueTemplate::Object(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        )
    }

    fn when(
        name: &str,
        expected: impl Into<MAAPrimitive>,
        value: impl Into<MAAValueTemplate>,
    ) -> MAAValueTemplate {
        MAAValueTemplate::Optional {
            conditions: [(name.to_owned(), expected.into())].into(),
            value: BoxedMAAValueTemplate::from(value),
        }
    }

    #[test]
    fn serde() {
        use serde_test::Token;

        let obj = fields([
            ("array", [1, 2].into()),
            ("bool", true.into()),
            ("float", 1.0.into()),
            ("int", 1.into()),
            ("object", fields([("key", "value".into())])),
            ("string", "string".into()),
            ("input_bool", BoolInput::new(Some(true)).into()),
            ("input_float", Input::new(Some(1.0)).into()),
            ("input_int", Input::new(Some(1)).into()),
            ("input_string", Input::new(Some("string".to_owned())).into()),
            // Each list has a second item for its default.
            (
                "select_int",
                SelectD::<i32>::from_iter([1, 2], NonZero::new(2))
                    .expect("two integers")
                    .into(),
            ),
            (
                "select_float",
                SelectD::<f32>::from_iter([1.0, 2.0], NonZero::new(2))
                    .expect("two floats")
                    .into(),
            ),
            (
                "select_string",
                SelectD::<String>::from_iter(["string1", "string2"], NonZero::new(2))
                    .expect("two strings")
                    .into(),
            ),
            ("optional", when("input_bool", true, Input::new(Some(1)))),
            (
                "optional_no_satisfied",
                when("input_bool", false, Input::new(Some(1))),
            ),
            (
                "optional_object",
                when(
                    "input_bool",
                    true,
                    fields([("key1", "value1".into()), ("key2", "value2".into())]),
                ),
            ),
        ]);

        serde_test::assert_de_tokens(&obj, &[
            Token::Map { len: Some(16) },
            Token::Str("array"),
            Token::Seq { len: Some(2) },
            Token::I32(1),
            Token::I32(2),
            Token::SeqEnd,
            Token::Str("bool"),
            Token::Bool(true),
            Token::Str("float"),
            Token::F32(1.0),
            Token::Str("int"),
            Token::I32(1),
            Token::Str("object"),
            Token::Map { len: Some(1) },
            Token::Str("key"),
            Token::Str("value"),
            Token::MapEnd,
            Token::Str("string"),
            Token::Str("string"),
            Token::Str("input_bool"),
            Token::Map { len: Some(1) },
            Token::Str("default"),
            Token::Bool(true),
            Token::MapEnd,
            Token::Str("input_int"),
            Token::Map { len: Some(1) },
            Token::Str("default"),
            Token::I32(1),
            Token::MapEnd,
            Token::Str("input_float"),
            Token::Map { len: Some(1) },
            Token::Str("default"),
            Token::F32(1.0),
            Token::MapEnd,
            Token::Str("input_string"),
            Token::Map { len: Some(1) },
            Token::Str("default"),
            Token::Str("string"),
            Token::MapEnd,
            Token::Str("select_int"),
            Token::Map { len: Some(2) },
            Token::Str("alternatives"),
            Token::Seq { len: Some(2) },
            Token::I32(1),
            Token::I32(2),
            Token::SeqEnd,
            Token::Str("default_index"),
            Token::U64(2),
            Token::MapEnd,
            Token::Str("select_float"),
            Token::Map { len: Some(2) },
            Token::Str("alternatives"),
            Token::Seq { len: Some(2) },
            Token::F32(1.0),
            Token::F32(2.0),
            Token::SeqEnd,
            Token::Str("default_index"),
            Token::U64(2),
            Token::MapEnd,
            Token::Str("select_string"),
            Token::Map { len: Some(2) },
            Token::Str("alternatives"),
            Token::Seq { len: Some(2) },
            Token::Str("string1"),
            Token::Str("string2"),
            Token::SeqEnd,
            Token::Str("default_index"),
            Token::U64(2),
            Token::MapEnd,
            Token::Str("optional"),
            Token::Map { len: Some(2) },
            Token::Str("conditions"),
            Token::Map { len: Some(1) },
            Token::Str("input_bool"),
            Token::Bool(true),
            Token::MapEnd,
            Token::Str("default"),
            Token::I32(1),
            Token::MapEnd,
            Token::Str("optional_no_satisfied"),
            Token::Map { len: Some(2) },
            Token::Str("conditions"),
            Token::Map { len: Some(1) },
            Token::Str("input_bool"),
            Token::Bool(false),
            Token::MapEnd,
            Token::Str("default"),
            Token::I32(1),
            Token::MapEnd,
            Token::Str("optional_object"),
            Token::Map { len: Some(3) },
            Token::Str("conditions"),
            Token::Map { len: Some(1) },
            Token::Str("input_bool"),
            Token::Bool(true),
            Token::MapEnd,
            Token::Str("key1"),
            Token::Str("value1"),
            Token::Str("key2"),
            Token::Str("value2"),
            Token::MapEnd,
            Token::MapEnd,
        ]);

        let obj = obj.resolve().unwrap();

        serde_test::assert_ser_tokens(&obj, &[
            Token::Map { len: Some(15) },
            Token::Str("array"),
            Token::Seq { len: Some(2) },
            Token::U64(1),
            Token::U64(2),
            Token::SeqEnd,
            Token::Str("bool"),
            Token::Bool(true),
            Token::Str("float"),
            Token::F64(1.0),
            Token::Str("int"),
            Token::U64(1),
            Token::Str("object"),
            Token::Map { len: Some(1) },
            Token::Str("key"),
            Token::Str("value"),
            Token::MapEnd,
            Token::Str("string"),
            Token::Str("string"),
            Token::Str("input_bool"),
            Token::Bool(true),
            Token::Str("input_float"),
            Token::F64(1.0),
            Token::Str("input_int"),
            Token::U64(1),
            Token::Str("input_string"),
            Token::Str("string"),
            Token::Str("select_int"),
            Token::U64(2),
            Token::Str("select_float"),
            Token::F64(2.0),
            Token::Str("select_string"),
            Token::Str("string2"),
            Token::Str("optional"),
            Token::U64(1),
            Token::Str("optional_object"),
            Token::Map { len: Some(2) },
            Token::Str("key1"),
            Token::Str("value1"),
            Token::Str("key2"),
            Token::Str("value2"),
            Token::MapEnd,
            Token::MapEnd,
        ]);
    }

    #[test]
    fn resolve_optionals() {
        let input = BoolInput::new(Some(true));

        let value = fields([
            ("input", input.clone().into()),
            ("array", [1].into()),
            ("primitive", 1.into()),
            ("optional", when("input", true, input.clone())),
            ("optional_no_satisfied", when("input", false, input.clone())),
            ("optional_no_exist", when("no_exist", true, input.clone())),
            ("optional_chain", when("optional", true, input.clone())),
            (
                "optional_nested",
                when(
                    "optional",
                    true,
                    fields([("nested", when("optional", true, input.clone()))]),
                ),
            ),
        ]);

        let optional_uninitialized = value.get("optional").unwrap().clone();
        assert!(matches!(
            optional_uninitialized.resolve().unwrap_err(),
            Error::OptionalNotInObject,
        ));

        assert_eq!(
            value.get("input").unwrap(),
            &MAAValueTemplate::from(input.clone())
        );
        assert_eq!(
            value.get("array").unwrap(),
            &MAAValueTemplate::Array(vec![1.into()])
        );
        assert_eq!(value.get("primitive").unwrap(), &MAAValueTemplate::from(1));
        assert!(matches!(
            value.get("optional").unwrap(),
            MAAValueTemplate::Optional { .. }
        ));
        assert!(matches!(
            value.get("optional_no_satisfied").unwrap(),
            MAAValueTemplate::Optional { .. }
        ));
        assert!(matches!(
            value.get("optional_no_exist").unwrap(),
            MAAValueTemplate::Optional { .. }
        ));
        assert!(matches!(
            value.get("optional_chain").unwrap(),
            MAAValueTemplate::Optional { .. }
        ));
        assert!(matches!(
            value.get("optional_nested").unwrap(),
            MAAValueTemplate::Optional { .. }
        ));

        let value = value.resolve().unwrap();

        assert_eq!(value.get("input").unwrap(), &Value::from(true));
        assert_eq!(value.get("array").unwrap(), &Value::Array(vec![1.into()]));
        assert_eq!(value.get("primitive").unwrap(), &Value::from(1));
        assert_eq!(value.get("optional").unwrap(), &Value::from(true));
        assert_eq!(value.get("optional_no_satisfied"), None);
        assert_eq!(value.get("optional_no_exist"), None);
        assert_eq!(value.get("optional_chain").unwrap(), &Value::from(true));
        assert_eq!(value.get("optional_nested").unwrap(), &object!());

        let value = fields([
            ("optional1", when("optional2", true, input.clone())),
            ("optional2", when("optional1", true, input.clone())),
        ]);
        assert!(matches!(
            value.resolve().unwrap_err(),
            Error::CircularDependency,
        ));

        let value = fields([
            ("optional1", when("optional2", true, input.clone())),
            ("optional2", when("optional3", true, input.clone())),
            ("optional3", when("optional1", true, input.clone())),
        ]);
        assert!(matches!(
            value.resolve().unwrap_err(),
            Error::CircularDependency,
        ));
    }

    #[test]
    fn all_sibling_conditions_must_match() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let value: MAAValueTemplate = serde_json::from_value(serde_json::json!({
            "enabled": { "deps": {"mode": "daily", "active": true}, "default": 42 },
            "skipped": { "deps": {"mode": "daily", "active": false}, "default": 1 },
            "active": true,
            "mode": "daily"
        }))?;
        let resolved = value.resolve()?;
        assert_eq!(resolved["enabled"], 42);
        assert!(resolved.get("skipped").is_none());
        Ok(())
    }

    #[test]
    fn resolve_json_preserves_v1_conditions_and_numbers() -> Result<()> {
        let value: serde_json::Value = fields([
            ("match", when("ratio", 0.1_f32, ["ok"])),
            ("ratio", Input::new(Some(0.1_f32)).into()),
            ("one", 1.into()),
            ("wrong_type", when("one", 1.0, true)),
            ("inf", f32::INFINITY.into()),
            ("same", when("inf", f32::INFINITY, true)),
            ("opposite", when("inf", f32::NEG_INFINITY, true)),
            ("nan", f32::NAN.into()),
            ("not_equal", when("nan", f32::NAN, true)),
        ])
        .resolve()?;
        assert_eq!(
            value.to_string(),
            r#"{"ratio":0.1,"match":["ok"],"one":1,"inf":null,"same":true,"nan":null}"#
        );
        Ok(())
    }

    #[test]
    fn resolved_objects_deserialize_as_typed_data()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        #[derive(Deserialize)]
        struct Config {
            count: i32,
            items: Vec<String>,
            skipped: Option<bool>,
        }
        let template = fields([
            ("count", Input::new(Some(2)).into()),
            ("items", ["first", "second"].into()),
            ("skipped", when("count", 0, true)),
        ]);
        let config = Config::deserialize(template.resolve()?)?;
        assert_eq!(config.count, 2);
        assert_eq!(config.items, ["first", "second"]);
        assert_eq!(config.skipped, None);
        Ok(())
    }

    #[test]
    fn resolve_primitives() {
        // Test resolving primitive values directly
        assert_eq!(
            MAAValueTemplate::from(42).resolve().unwrap(),
            Value::from(42)
        );

        assert_eq!(
            MAAValueTemplate::from(true).resolve().unwrap(),
            Value::from(true)
        );

        assert_eq!(
            MAAValueTemplate::from("hello").resolve().unwrap(),
            Value::from("hello")
        );

        assert_eq!(
            MAAValueTemplate::from(2.14).resolve().unwrap(),
            Value::from(2.14)
        );
    }

    #[test]
    fn resolve_arrays() {
        // Test resolving simple array
        let array = MAAValueTemplate::from([1, 2, 3]);
        let resolved = array.resolve().unwrap();
        assert_eq!(resolved, Value::from([1, 2, 3]));

        // Test resolving empty array
        let empty: [i32; 0] = [];
        let empty_resolved = MAAValueTemplate::from(empty).resolve().unwrap();
        assert_eq!(empty_resolved, Value::from(empty));

        // Test resolving array with inputs
        let with_inputs = MAAValueTemplate::from([
            MAAValueTemplate::from(1),
            MAAValueTemplate::from(Input::new(Some(2))),
            MAAValueTemplate::from(3),
        ]);
        let resolved = with_inputs.resolve().unwrap();
        let slice = resolved.as_array().unwrap();
        assert_eq!(slice.len(), 3);
        assert_eq!(slice[0].as_i64(), Some(1));
        assert_eq!(slice[1].as_i64(), Some(2));
        assert_eq!(slice[2].as_i64(), Some(3));
    }

    #[test]
    fn resolve_objects() {
        // Test resolving simple object
        let resolved = object!("key1" => 1, "key2" => "value");

        assert_eq!(resolved.get("key1").unwrap().as_i64(), Some(1));
        assert_eq!(resolved.get("key2").unwrap().as_str(), Some("value"));

        // Test resolving empty object
        let resolved_empty = object!();
        assert_eq!(resolved_empty.as_map().unwrap().len(), 0);

        // Test resolving object with inputs
        let with_inputs = fields([("direct", 1.into()), ("input", Input::new(Some(2)).into())]);
        let resolved = with_inputs.resolve().unwrap();
        assert_eq!(resolved.get("direct").unwrap().as_i64(), Some(1));
        assert_eq!(resolved.get("input").unwrap().as_i64(), Some(2));
    }

    mod serde_tests {
        use serde_json::{self, json};

        use super::*;

        mod deserialize {
            use super::*;

            #[test]
            fn empty_map_is_object() {
                // Test that an empty map is deserialized as an object instead of an input
                let json = json!({});
                let value: MAAValueTemplate = serde_json::from_value(json).unwrap();
                assert!(matches!(value, MAAValueTemplate::Object(_)));
            }

            #[test]
            fn input_variant() {
                // Test Input variant with default value
                let json = json!({"default": 42});
                let value: MAAValueTemplate = serde_json::from_value(json).unwrap();
                assert!(matches!(value, MAAValueTemplate::Input(_)));

                // Test Input variant with description
                let json = json!({
                    "default": "hello",
                    "description": "Enter a greeting"
                });
                let value: MAAValueTemplate = serde_json::from_value(json).unwrap();
                assert!(matches!(value, MAAValueTemplate::Input(_)));
            }

            #[test]
            fn optional_variant() {
                // Test Optional variant with "conditions" key
                let json = json!({
                    "conditions": {"enabled": true},
                    "default": 42
                });
                let value: MAAValueTemplate = serde_json::from_value(json).unwrap();
                assert!(matches!(value, MAAValueTemplate::Optional { .. }));

                // Test Optional variant with "deps" alias
                let json = json!({
                    "deps": {"flag": false},
                    "default": "value"
                });
                let value: MAAValueTemplate = serde_json::from_value(json).unwrap();
                assert!(matches!(value, MAAValueTemplate::Optional { .. }));

                // Test Optional with flatten (object value)
                let json = json!({
                    "conditions": {"mode": "advanced"},
                    "key1": "value1",
                    "key2": "value2"
                });
                let value: MAAValueTemplate = serde_json::from_value(json).unwrap();
                assert!(matches!(value, MAAValueTemplate::Optional { .. }));
            }

            #[test]
            fn resolved_value_preserves_object_order() {
                let value: Value =
                    serde_json::from_str(r#"{"z":1,"a":{"k2":2,"k1":1},"m":3}"#).unwrap();

                let keys = value
                    .as_map()
                    .unwrap()
                    .keys()
                    .map(String::as_str)
                    .collect::<Vec<_>>();
                assert_eq!(keys, ["z", "a", "m"]);

                let nested_keys = value
                    .get("a")
                    .unwrap()
                    .as_map()
                    .unwrap()
                    .keys()
                    .map(String::as_str)
                    .collect::<Vec<_>>();
                assert_eq!(nested_keys, ["k2", "k1"]);
            }
        }

        mod serialize {
            use super::*;

            #[test]
            fn resolved_value() {
                // Test that Value serializes correctly
                let value = object!(
                    "primitive" => 42,
                    "array" => [1, 2, 3],
                    "nested" => object!("key" => "value")
                );

                let json = serde_json::to_value(&value).unwrap();

                assert_eq!(json["primitive"], 42);
                assert_eq!(json["array"], json!([1, 2, 3]));
                assert_eq!(json["nested"]["key"], "value");
            }

            #[test]
            fn resolved_value_preserves_object_order() {
                let value = object!(
                    "z" => 1,
                    "a" => object!(
                        "k2" => 2,
                        "k1" => 1,
                    ),
                    "m" => 3,
                );

                assert_eq!(
                    serde_json::to_string(&value).unwrap(),
                    r#"{"z":1,"a":{"k2":2,"k1":1},"m":3}"#
                );
            }
        }

        mod integration {
            use super::*;

            #[test]
            fn resolve_inputs_then_serialize() {
                // Test that Input variants resolve to their default values
                let value = fields([
                    ("direct", 42.into()),
                    ("from_input", Input::new(Some(100)).into()),
                    (
                        "array_with_input",
                        MAAValueTemplate::Array(vec![1.into(), Input::new(Some(2)).into()]),
                    ),
                ]);

                let json = value.resolve().unwrap();

                // Inputs should be resolved to their default values
                assert_eq!(json["direct"], 42);
                assert_eq!(json["from_input"], 100);
                assert_eq!(json["array_with_input"][0], 1);
                assert_eq!(json["array_with_input"][1], 2);
            }

            #[test]
            fn resolve_optionals_then_serialize() {
                // Test that Optional variants are evaluated based on conditions
                let value = fields([
                    ("flag", true.into()),
                    ("conditional", when("flag", true, 42)),
                    ("not_included", when("flag", false, 99)),
                ]);

                let json = value.resolve().unwrap();

                // Satisfied optional should be included
                assert_eq!(json["conditional"], 42);

                // Unsatisfied optional should not be included
                assert!(json.get("not_included").is_none());
            }
        }
    }
}
