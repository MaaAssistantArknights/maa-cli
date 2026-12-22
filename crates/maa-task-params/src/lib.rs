#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Task parameters that may ask for input or depend on each other.
//!
//! A parameter is plain data unless it is an object with one of these keys:
//!
//! - `input`: the value is asked for when the task is resolved.
//! - `if`: the parameter is kept only if its siblings have the given values. It must come with
//!   either `input` or `value`.
//!
//! ```yaml
//! stage:
//!   input:
//!     id: stage                 # answered by a preset with the same id
//!     description: a stage to fight
//!     options:
//!       - CE-5
//!       - { value: CE-6, description: LMB }
//!     default_index: 2          # CE-6
//!     allow_custom: true
//! medicine:
//!   if: { stage: CE-6 }
//!   input: { type: int }        # asked again until answered, an error in batch mode
//! series:
//!   if: { stage: CE-6 }
//!   value: 0
//! ```
//!
//! `type` is `bool`, `int`, `float` or `string`. It can be omitted if `default` or `options` tells
//! the type. Integers use the JSON number range (`i64::MIN` through `u64::MAX`). Floats must be
//! finite `f64` values. Integer options and defaults for a float input must be exactly
//! representable as `f64`, as must integer answers in the same range. Parameters cannot contain
//! `null`.
//!
//! Use `default` for a plain input. With `options`, use `default_index` instead. It counts
//! from 1 and must refer to a listed option. Reordering options can change the default.
//! Omitting the default makes an answer required.
//!
//! Presets always use the value directly. The value must match a listed option unless
//! `allow_custom: true` is set. In the terminal, choose Other to enter a custom value
//! that looks like a menu index. Other cannot be the default.
//!
//! The names of the parameters themselves are never treated as keys, so a parameter can be called
//! `input` or `if`.
//!
//! ```
//! use maa_question::Resolver;
//! use maa_task_params::ParamsTemplate;
//! use serde_json::{Map, Value, json};
//!
//! let template = ParamsTemplate::try_from(json!({
//!     "stage": { "input": { "options": ["CE-5", "CE-6"], "default_index": 2 } },
//!     "medicine": { "if": { "stage": "CE-6" }, "value": 3 }
//! }))?;
//! let params: Map<String, Value> = template.resolve(&mut Resolver::batch())?;
//! assert_eq!(params["medicine"], 3);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod input;
mod parse;

use std::collections::BTreeSet;

use indexmap::IndexMap;
use input::{FiniteFloat, Input};
use maa_question::Resolver;
pub use parse::ParseError;
use serde::Deserialize;
use serde_json::{Map, Value};

type Fields = IndexMap<String, Field>;

/// Parameters of a task before inputs and conditions are resolved.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(try_from = "Value")]
pub struct ParamsTemplate(Fields);

#[derive(Debug, Clone, PartialEq)]
struct Field {
    /// Expected values of sibling fields.
    condition: Map<String, Value>,
    value: Template,
}

#[derive(Debug, Clone, PartialEq)]
enum Template {
    Primitive(Value),
    Array(Vec<Template>),
    Object(Fields),
    Input(Input),
}

#[derive(Debug, thiserror::Error)]
pub enum ResolveError {
    #[error("`{field}` depends on `{dependency}`, which does not exist")]
    UnknownDependency { field: String, dependency: String },
    #[error("`{0}` depends on itself")]
    CircularDependency(String),
    #[error("Failed to get an input value")]
    Input(#[from] maa_question::Error),
}

impl ResolveError {
    fn prepend(mut self, prefix: &str) -> Self {
        match &mut self {
            Self::UnknownDependency { field, dependency } => {
                field.insert_str(0, prefix);
                dependency.insert_str(0, prefix);
            }
            Self::CircularDependency(field) => field.insert_str(0, prefix),
            Self::Input(_) => {}
        }
        self
    }
}

impl ParamsTemplate {
    /// Returns the ids of all inputs, including those in fields whose condition may not be met.
    pub fn input_ids(&self) -> BTreeSet<&str> {
        let mut ids = BTreeSet::new();
        collect_ids(&self.0, &mut ids);
        ids
    }

    /// Replaces parameters with those of another template and adds the ones that are missing.
    ///
    /// Only plain objects are merged, recursively. A list, or a parameter with `input` or `if` on
    /// either side, is replaced as a whole. Replaced parameters keep their position.
    pub fn merge_from(&mut self, other: &Self) {
        merge_fields(&mut self.0, &other.0);
    }

    /// Resolves the template to a JSON object, omitting fields whose condition is not met.
    ///
    /// Each call evaluates the template independently using the supplied resolver.
    /// A field is resolved after the fields it depends on. A dropped field does not meet any
    /// condition. Dependency errors include the full path to each field, including array indices.
    pub fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<Map<String, Value>, ResolveError> {
        resolve_fields(&self.0, resolver)
    }
}

fn merge_fields(fields: &mut Fields, other: &Fields) {
    for (name, field) in other {
        if let Some(Field {
            condition,
            value: Template::Object(current),
        }) = fields.get_mut(name)
            && let Template::Object(new) = &field.value
            && condition.is_empty()
            && field.condition.is_empty()
        {
            merge_fields(current, new);
        } else {
            fields.insert(name.clone(), field.clone());
        }
    }
}

fn collect_ids<'a>(fields: &'a Fields, ids: &mut BTreeSet<&'a str>) {
    fn visit<'a>(template: &'a Template, ids: &mut BTreeSet<&'a str>) {
        match template {
            Template::Primitive(_) => {}
            Template::Array(items) => items.iter().for_each(|item| visit(item, ids)),
            Template::Object(fields) => collect_ids(fields, ids),
            Template::Input(input) => ids.extend(input.id()),
        }
    }

    fields.values().for_each(|field| visit(&field.value, ids));
}

impl Template {
    fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<Value, ResolveError> {
        match self {
            Self::Primitive(value) => Ok(value.clone()),
            Self::Array(items) => items
                .iter()
                .enumerate()
                .map(|(i, item)| {
                    item.resolve(resolver)
                        .map_err(|error| error.prepend(&format!("[{i}]")))
                })
                .collect::<Result<_, _>>()
                .map(Value::Array),
            Self::Object(fields) => resolve_fields(fields, resolver)
                .map(Value::Object)
                .map_err(|error| error.prepend(".")),
            Self::Input(input) => Ok(input.resolve(resolver)?),
        }
    }
}

fn resolve_fields(
    fields: &Fields,
    resolver: &mut Resolver<'_>,
) -> Result<Map<String, Value>, ResolveError> {
    let mut resolved = Map::with_capacity(fields.len());
    for (name, Field { condition, value }) in dependency_order(fields)? {
        let met = condition.iter().all(|(dependency, expected)| {
            resolved
                .get(dependency)
                .is_some_and(|actual| matches_value(actual, expected))
        });
        if met {
            let value = value
                .resolve(resolver)
                .map_err(|error| error.prepend(name))?;
            resolved.insert(name.to_owned(), value);
        }
    }
    Ok(resolved)
}

/// Sorts fields so that each one comes after its dependencies.
fn dependency_order(fields: &Fields) -> Result<Vec<(&str, &Field)>, ResolveError> {
    enum Mark {
        Visiting,
        Visited,
    }

    fn visit<'a>(
        name: &'a str,
        field: &'a Field,
        fields: &'a Fields,
        marks: &mut IndexMap<&'a str, Mark>,
        order: &mut Vec<(&'a str, &'a Field)>,
    ) -> Result<(), ResolveError> {
        match marks.get(name) {
            Some(Mark::Visited) => return Ok(()),
            Some(Mark::Visiting) => {
                return Err(ResolveError::CircularDependency(name.to_owned()));
            }
            None => {}
        }
        marks.insert(name, Mark::Visiting);
        for dependency in field.condition.keys() {
            let Some(next) = fields.get(dependency) else {
                return Err(ResolveError::UnknownDependency {
                    field: name.to_owned(),
                    dependency: dependency.clone(),
                });
            };
            visit(dependency, next, fields, marks, order)?;
        }
        marks.insert(name, Mark::Visited);
        order.push((name, field));
        Ok(())
    }

    let mut marks = IndexMap::new();
    let mut order = Vec::with_capacity(fields.len());
    for (name, field) in fields {
        visit(name, field, fields, &mut marks, &mut order)?;
    }
    Ok(order)
}

fn matches_value(actual: &Value, expected: &Value) -> bool {
    match (actual, expected) {
        (Value::Number(a), Value::Number(b)) if a.is_f64() != b.is_f64() => matches!(
            (FiniteFloat::from_number(a), FiniteFloat::from_number(b)),
            (Ok(a), Ok(b)) if a == b
        ),
        _ => actual == expected,
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::io;

    use serde_json::json;

    use super::*;

    fn parse(yaml: &str) -> ParamsTemplate {
        yaml_serde::from_str(yaml).unwrap()
    }

    fn batch(answers: &[(&str, &str)]) -> Resolver<'static> {
        let answers = answers
            .iter()
            .map(|(id, answer)| (id.to_string(), answer.to_string()))
            .collect();
        Resolver::batch().with_presets(answers)
    }

    fn resolve(yaml: &str, answers: &[(&str, &str)]) -> Result<Value, ResolveError> {
        parse(yaml).resolve(&mut batch(answers)).map(Value::Object)
    }

    fn prompt(template: &ParamsTemplate, input: &str) -> Result<Value, ResolveError> {
        template
            .resolve(&mut Resolver::io(&mut input.as_bytes(), &mut io::sink()))
            .map(Value::Object)
    }

    const FIGHT: &str = "
stage: { input: { id: stage, options: [CE-5, CE-6], default_index: 2 } }
medicine: { if: { stage: CE-6 }, input: { id: medicine, default: 3 } }
series: { if: { stage: CE-5 }, value: 0 }
";

    #[test]
    fn plain_data_is_unchanged() {
        let yaml = "
stage: CE-6
select: [4, 5]
recruitment_time: { '3': 540 }
input: 1
if: true
nested: { value: 1, default: 2, description: text }
";
        assert_eq!(
            resolve(yaml, &[]).unwrap(),
            json!({
                "stage": "CE-6",
                "select": [4, 5],
                "recruitment_time": {"3": 540},
                "input": 1,
                "if": true,
                "nested": {"value": 1, "default": 2, "description": "text"},
            })
        );
    }

    #[test]
    fn json_numbers_keep_their_precision() -> Result<(), Box<dyn std::error::Error>> {
        let template: ParamsTemplate = serde_json::from_str(
            r#"{
            "large": 2147483649,
            "nested": [18446744073709551615, 1e100],
            "limit": {"input": {"options": [-9223372036854775808, 18446744073709551615],
                                "default_index": 2}}
        }"#,
        )?;
        let params = template.resolve(&mut Resolver::batch())?;
        assert_eq!(params["large"].as_u64(), Some(2_147_483_649));
        assert_eq!(params["nested"][0].as_u64(), Some(u64::MAX));
        assert_eq!(params["nested"][1].as_f64(), Some(1e100));
        assert_eq!(params["limit"].as_u64(), Some(u64::MAX));
        Ok(())
    }

    #[test]
    fn integer_answers_use_the_json_integer_range() -> Result<(), ResolveError> {
        let yaml = "a: { input: { id: a, type: int } }";
        for value in [json!(i64::MIN), json!(u64::MAX)] {
            assert_eq!(resolve(yaml, &[("a", &value.to_string())])?["a"], value);
        }
        for invalid in ["-9223372036854775809", "18446744073709551616"] {
            assert!(matches!(
                resolve(yaml, &[("a", invalid)]),
                Err(ResolveError::Input(_))
            ));
        }
        Ok(())
    }

    #[test]
    fn independent_prompts_follow_source_order() -> Result<(), Box<dyn std::error::Error>> {
        let template: ParamsTemplate = serde_json::from_str(
            r#"{
            "z": {"input": {"type": "int"}},
            "a": [{"z": {"input": {"type": "int"}}, "a": {"input": {"type": "int"}}}]
        }"#,
        )?;
        assert_eq!(
            prompt(&template, "1\n2\n3\n")?,
            json!({"z": 1, "a": [{"z": 2, "a": 3}]})
        );
        Ok(())
    }

    #[test]
    fn conditions_follow_answers() {
        assert_eq!(
            resolve(FIGHT, &[]).unwrap(),
            json!({"stage": "CE-6", "medicine": 3})
        );
        assert_eq!(
            resolve(FIGHT, &[("stage", "CE-5"), ("medicine", "1")]).unwrap(),
            json!({"stage": "CE-5", "series": 0})
        );
    }

    #[test]
    fn shared_template_resolves_independently_for_each_preset_map() -> Result<(), ResolveError> {
        let template = parse(FIGHT);
        let mut first = batch(&[("stage", "CE-5"), ("medicine", "unused")]);
        let mut second = batch(&[("stage", "CE-6"), ("medicine", "4")]);

        assert_eq!(
            Value::Object(template.resolve(&mut first)?),
            json!({"stage": "CE-5", "series": 0})
        );
        assert_eq!(
            Value::Object(template.resolve(&mut second)?),
            json!({"stage": "CE-6", "medicine": 4})
        );
        Ok(())
    }

    #[test]
    fn preset_selection_can_enable_an_interactive_question() -> Result<(), ResolveError> {
        let answers = [("stage".to_owned(), "CE-6".to_owned())].into();
        let mut input = "4\n".as_bytes();
        let mut output = io::sink();
        let mut resolver = Resolver::io(&mut input, &mut output).with_presets(answers);
        assert_eq!(
            Value::Object(parse(FIGHT).resolve(&mut resolver)?),
            json!({"stage": "CE-6", "medicine": 4})
        );
        Ok(())
    }

    #[test]
    fn custom_integers_are_distinct_from_menu_indices() -> Result<(), ResolveError> {
        let yaml = "times: { input: { id: times, options: [10, 20], allow_custom: true } }";
        let template = parse(yaml);
        for (input, expected) in [("2\n", 20), ("3\n2\n", 2)] {
            assert_eq!(prompt(&template, input)?, json!({"times": expected}));
        }
        assert_eq!(resolve(yaml, &[("times", "2")])?, json!({"times": 2}));
        assert!(matches!(
            resolve(yaml, &[("times", "2.5")]),
            Err(ResolveError::Input(_))
        ));

        let strict = "times: { input: { id: times, options: [10, 20] } }";
        assert!(matches!(resolve(strict, &[]), Err(ResolveError::Input(_))));
        assert!(matches!(
            resolve(strict, &[("times", "2")]),
            Err(ResolveError::Input(maa_question::Error::InvalidPreset { id, .. })) if id == "times"
        ));
        Ok(())
    }

    #[test]
    fn default_index_and_preset_values_are_independent() -> Result<(), ResolveError> {
        let yaml = "n: { input: { id: n, options: [2, 3], default_index: 2 } }";
        assert_eq!(resolve(yaml, &[])?["n"], 3);
        assert_eq!(prompt(&parse(yaml), "\n")?["n"], 3);
        assert_eq!(resolve(yaml, &[("n", "2")])?["n"], 2);
        Ok(())
    }

    #[test]
    fn float_selection_uses_a_listed_default_and_accepts_custom_presets() -> Result<(), ResolveError>
    {
        let yaml = "
ratio:
  input: { id: ratio, type: float, options: [0.5, 1], default_index: 1, allow_custom: true }
";
        assert_eq!(resolve(yaml, &[])?, json!({"ratio": 0.5}));
        assert_eq!(resolve(yaml, &[("ratio", "2.5")])?, json!({"ratio": 2.5}));
        Ok(())
    }

    #[test]
    fn float_answers_reject_non_finite_values_and_lossy_integers() {
        let yaml = "ratio: { input: { id: ratio, type: float, default: 1 } }";
        for value in ["NaN", "inf", "-inf", "1e999", "9007199254740993"] {
            assert!(
                matches!(
                    resolve(yaml, &[("ratio", value)]),
                    Err(ResolveError::Input(_))
                ),
                "{value}"
            );
        }
    }

    #[test]
    fn invalid_float_answers_retry_in_the_same_prompt() -> Result<(), ResolveError> {
        for (yaml, input, expected) in [
            ("ratio: { input: { type: float } }", "NaN\n0.5\n", 0.5_f64),
            (
                "ratio: { input: { type: float, options: [10], allow_custom: true } }",
                "2\n1e999\n1\n",
                1.0,
            ),
        ] {
            assert_eq!(prompt(&parse(yaml), input)?, json!({"ratio": expected}));
        }
        Ok(())
    }

    #[test]
    fn dependencies_are_resolved_first() {
        let yaml = "
c: { if: { b: 1 }, value: 1 }
b: { if: { a: 1 }, value: 1 }
a: { input: { id: a, default: 1 } }
";
        assert_eq!(resolve(yaml, &[]).unwrap(), json!({"a": 1, "b": 1, "c": 1}));
        assert_eq!(resolve(yaml, &[("a", "2")]).unwrap(), json!({"a": 2}));
    }

    #[test]
    fn numeric_conditions_ignore_the_number_type() {
        let yaml = "
a: { input: { type: float, default: 1 } }
b: { if: { a: 1 }, value: true }
";
        assert_eq!(resolve(yaml, &[]).unwrap(), json!({"a": 1.0, "b": true}));
    }

    #[test]
    fn numeric_conditions_do_not_round_integers() -> Result<(), ResolveError> {
        let yaml = "
integer: 9007199254740993
float: 9007199254740992.0
a: { if: { integer: 9007199254740992.0 }, value: true }
b: { if: { float: 9007199254740993 }, value: true }
c: { if: { float: 9007199254740992 }, value: true }
";
        assert_eq!(
            resolve(yaml, &[])?,
            json!({"integer": 9_007_199_254_740_993_u64, "float": 9_007_199_254_740_992.0, "c": true})
        );
        Ok(())
    }

    #[test]
    fn nested_dependency_errors_include_the_path() {
        let missing = "base: { rooms: [{}, { medicine: { if: { stage: CE-6 }, value: 1 } }] }";
        assert!(matches!(
            resolve(missing, &[]),
            Err(ResolveError::UnknownDependency { field, dependency })
                if field == "base.rooms[1].medicine" && dependency == "base.rooms[1].stage"
        ));
        let cycle = "rooms: [{ a: { if: { b: 1 }, value: 1 }, b: { if: { a: 1 }, value: 1 } }]";
        assert!(matches!(
            resolve(cycle, &[]),
            Err(ResolveError::CircularDependency(field)) if field == "rooms[0].a"
        ));
    }

    #[test]
    fn nested_fields_are_resolved() {
        let yaml = "
outer:
  a: { input: { default: true } }
  b: { if: { a: false }, value: 1 }
list: [{ input: { default: x } }, y]
";
        assert_eq!(
            resolve(yaml, &[]).unwrap(),
            json!({"outer": {"a": true}, "list": ["x", "y"]})
        );
    }

    #[test]
    fn invalid_dependencies_are_errors() {
        assert_eq!(
            resolve("a: { if: { b: 1 }, value: 1 }", &[])
                .unwrap_err()
                .to_string(),
            "`a` depends on `b`, which does not exist"
        );
        assert!(matches!(
            resolve(
                "{ a: { if: { b: 1 }, value: 1 }, b: { if: { a: 1 }, value: 1 } }",
                &[]
            ),
            Err(ResolveError::CircularDependency(_))
        ));
    }

    #[test]
    fn missing_answer_is_an_error_in_batch_mode() {
        let error = resolve("medicine: { input: { type: int } }", &[]).unwrap_err();
        let source = std::error::Error::source(&error).unwrap();
        assert_eq!(
            source.to_string(),
            "No default answer for question `medicine`"
        );
        assert_eq!(
            resolve("medicine: { input: { type: int, id: m } }", &[("m", "3")]).unwrap(),
            json!({"medicine": 3})
        );
    }

    #[test]
    fn plain_objects_are_merged() {
        let mut template = parse("a: { x: 1, y: { p: 1, q: 1 } }\nb: 1\nc: [1, 2]");
        template.merge_from(&parse("c: [3]\na: { y: { q: 2 }, z: 3 }\nd: 4"));
        assert_eq!(
            template,
            parse("a: { x: 1, y: { p: 1, q: 2 }, z: 3 }\nb: 1\nc: [3]\nd: 4")
        );
        let params = template.resolve(&mut Resolver::batch()).unwrap();
        assert!(params.keys().eq(["a", "b", "c", "d"]));
    }

    #[test]
    fn parameters_with_input_or_if_are_replaced_as_a_whole() {
        for (base, other) in [
            ("a: { input: { default: 1 } }", "a: { x: 1 }"),
            ("a: { x: 1 }", "a: { input: { default: 1 } }"),
            ("a: { if: { b: 1 }, value: { x: 1 } }", "a: { y: 1 }"),
            ("a: { x: 1 }", "a: { if: { b: 1 }, value: { y: 1 } }"),
            (
                "a: { if: { b: 1 }, value: { x: 1 } }",
                "a: { if: { b: 1 }, value: { y: 1 } }",
            ),
            ("a: { x: 1 }", "a: 1"),
            ("a: 1", "a: { x: 1 }"),
        ] {
            let mut template = parse(base);
            template.merge_from(&parse(other));
            assert_eq!(template, parse(other), "{base}");
        }
    }

    #[test]
    fn input_ids_include_unmet_fields() {
        let yaml = "
a: { if: { b: 1 }, input: { id: x, default: 1 } }
b: 2
c: [{ input: { id: y, default: 1 } }, { d: { input: { id: z, default: 1 } } }]
e: { input: { default: 1 } }
";
        assert_eq!(parse(yaml).input_ids(), BTreeSet::from(["x", "y", "z"]));
    }

    #[test]
    fn formats_are_equivalent() {
        let toml = r#"
stage.input = { id = "stage", options = ["CE-5", "CE-6"], default_index = 2 }
medicine = { if = { stage = "CE-6" }, input = { id = "medicine", default = 3 } }
series = { if = { stage = "CE-5" }, value = 0 }
"#;
        let json = r#"{
  "stage": { "input": { "id": "stage", "options": ["CE-5", "CE-6"], "default_index": 2 } },
  "medicine": { "if": { "stage": "CE-6" }, "input": { "id": "medicine", "default": 3 } },
  "series": { "if": { "stage": "CE-5" }, "value": 0 }
}"#;
        assert_eq!(
            toml::from_str::<ParamsTemplate>(toml).unwrap(),
            parse(FIGHT)
        );
        assert_eq!(
            serde_json::from_str::<ParamsTemplate>(json).unwrap(),
            parse(FIGHT)
        );
    }
}
