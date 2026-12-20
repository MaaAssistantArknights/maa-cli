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
//!     default: CE-6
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
//! the type. Integers are accepted where a float is expected.
//!
//! With `options`, answers and defaults must match a listed value unless `allow_custom: true`
//! is set. Custom values still follow the input type (`int`, `float` or `string`). In the
//! terminal, choose Other to enter a value that looks like a menu index. Presets always use
//! the value directly.
//!
//! The names of the parameters themselves are never treated as keys, so a parameter can be called
//! `input` or `if`.

mod input;
mod parse;

use std::collections::BTreeSet;

use input::Input;
use maa_question::Resolver;
use maa_value::{map::StringMap, primitive::MAAPrimitive, value::MAAValue};
pub use parse::ParseError;
use serde::Deserialize;

/// Parameters of a task before inputs and conditions are resolved.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(try_from = "StringMap<MAAValue>")]
pub struct ParamsTemplate(StringMap<Field>);

#[derive(Debug, Clone, PartialEq)]
struct Field {
    /// Expected values of sibling fields.
    condition: StringMap<MAAPrimitive>,
    value: Template,
}

#[derive(Debug, Clone, PartialEq)]
enum Template {
    Primitive(MAAPrimitive),
    Array(Vec<Template>),
    Object(StringMap<Field>),
    Input(Input),
}

#[derive(Debug, thiserror::Error)]
pub enum ResolveError {
    #[error("`{field}` depends on `{dependency}`, which does not exist")]
    UnknownDependency { field: String, dependency: String },
    #[error("`{0}` depends on itself")]
    CircularDependency(String),
    #[error("Failed to get an input value")]
    Input(#[source] Box<dyn std::error::Error + Send + Sync>),
}

impl ParamsTemplate {
    /// Returns the ids of all inputs, including those in fields whose condition may not be met.
    pub fn input_ids(&self) -> BTreeSet<&str> {
        let mut ids = BTreeSet::new();
        collect_ids(&self.0, &mut ids);
        ids
    }

    /// Asks for inputs and drops the fields whose condition is not met.
    ///
    /// A field is resolved after the fields it depends on. A dropped field does not meet any
    /// condition.
    pub fn resolve(self, resolver: &mut impl Resolver) -> Result<MAAValue, ResolveError> {
        resolve_fields(self.0, resolver)
    }
}

fn collect_ids<'a>(fields: &'a StringMap<Field>, ids: &mut BTreeSet<&'a str>) {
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
    fn resolve(self, resolver: &mut impl Resolver) -> Result<MAAValue, ResolveError> {
        match self {
            Self::Primitive(value) => Ok(value.into()),
            Self::Array(items) => items
                .into_iter()
                .map(|item| item.resolve(resolver))
                .collect::<Result<_, _>>()
                .map(MAAValue::Array),
            Self::Object(fields) => resolve_fields(fields, resolver),
            Self::Input(input) => input
                .resolve(resolver)
                .map(MAAValue::Primitive)
                .map_err(|error| ResolveError::Input(Box::new(error))),
        }
    }
}

fn resolve_fields(
    mut fields: StringMap<Field>,
    resolver: &mut impl Resolver,
) -> Result<MAAValue, ResolveError> {
    let mut resolved = StringMap::new();
    for name in dependency_order(&fields)? {
        let Some(Field { condition, value }) = fields.swap_remove(&name) else {
            continue;
        };
        let met = condition.iter().all(|(dependency, expected)| {
            resolved
                .get(dependency)
                .is_some_and(|actual| matches_value(actual, expected))
        });
        if met {
            resolved.insert(name, value.resolve(resolver)?);
        }
    }
    Ok(MAAValue::Object(resolved))
}

/// Sorts fields so that each one comes after its dependencies.
fn dependency_order(fields: &StringMap<Field>) -> Result<Vec<String>, ResolveError> {
    enum Mark {
        Visiting,
        Visited,
    }

    fn visit<'a>(
        name: &'a str,
        field: &'a Field,
        fields: &'a StringMap<Field>,
        marks: &mut StringMap<Mark>,
        order: &mut Vec<String>,
    ) -> Result<(), ResolveError> {
        match marks.get(name) {
            Some(Mark::Visited) => return Ok(()),
            Some(Mark::Visiting) => {
                return Err(ResolveError::CircularDependency(name.to_owned()));
            }
            None => {}
        }
        marks.insert(name.to_owned(), Mark::Visiting);
        for dependency in field.condition.keys() {
            let Some(next) = fields.get(dependency) else {
                return Err(ResolveError::UnknownDependency {
                    field: name.to_owned(),
                    dependency: dependency.clone(),
                });
            };
            visit(dependency, next, fields, marks, order)?;
        }
        marks.insert(name.to_owned(), Mark::Visited);
        order.push(name.to_owned());
        Ok(())
    }

    let mut marks = StringMap::new();
    let mut order = Vec::with_capacity(fields.len());
    for (name, field) in fields {
        visit(name, field, fields, &mut marks, &mut order)?;
    }
    Ok(order)
}

fn matches_value(actual: &MAAValue, expected: &MAAPrimitive) -> bool {
    match (actual, expected) {
        (MAAValue::Primitive(MAAPrimitive::Float(a)), MAAPrimitive::Int(b)) => *a == *b as f32,
        (MAAValue::Primitive(MAAPrimitive::Int(a)), MAAPrimitive::Float(b)) => *a as f32 == *b,
        _ => actual == expected,
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_question::{BatchResolver, IoResolver, PresetResolver};
    use maa_value::prelude::*;

    use super::*;

    fn parse(yaml: &str) -> ParamsTemplate {
        yaml_serde::from_str(yaml).unwrap()
    }

    fn resolve(yaml: &str, answers: &[(&str, &str)]) -> Result<MAAValue, ResolveError> {
        let answers = answers
            .iter()
            .map(|(id, answer)| (id.to_string(), answer.to_string()))
            .collect();
        parse(yaml).resolve(&mut PresetResolver::new(answers, BatchResolver))
    }

    const FIGHT: &str = "
stage: { input: { id: stage, options: [CE-5, CE-6], default: CE-6 } }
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
            object!(
                "stage" => "CE-6",
                "select" => [4, 5],
                "recruitment_time" => object!("3" => 540),
                "input" => 1,
                "if" => true,
                "nested" => object!("value" => 1, "default" => 2, "description" => "text"),
            )
        );
    }

    #[test]
    fn conditions_follow_answers() {
        assert_eq!(
            resolve(FIGHT, &[]).unwrap(),
            object!("stage" => "CE-6", "medicine" => 3)
        );
        assert_eq!(
            resolve(FIGHT, &[("stage", "CE-5"), ("medicine", "1")]).unwrap(),
            object!("stage" => "CE-5", "series" => 0)
        );
    }

    #[test]
    fn preset_selection_can_enable_an_interactive_question() -> Result<(), ResolveError> {
        let answers = [("stage".to_owned(), "CE-6".to_owned())].into();
        let io = IoResolver::new("4\n".as_bytes(), Vec::new());
        let mut resolver = PresetResolver::new(answers, io);
        assert_eq!(
            parse(FIGHT).resolve(&mut resolver)?,
            object!("stage" => "CE-6", "medicine" => 4)
        );
        Ok(())
    }

    #[test]
    fn custom_integers_are_distinct_from_menu_indices() {
        let yaml = "times: { input: { id: times, options: [10, 20], allow_custom: true } }";
        for (input, expected) in [("2\n", 20), ("3\n2\n", 2)] {
            let mut resolver = IoResolver::new(input.as_bytes(), Vec::new());
            assert_eq!(
                parse(yaml).resolve(&mut resolver).unwrap(),
                object!("times" => expected)
            );
        }
        assert_eq!(
            resolve(yaml, &[("times", "2")]).unwrap(),
            object!("times" => 2)
        );
        assert!(matches!(
            resolve(yaml, &[("times", "2.5")]),
            Err(ResolveError::Input(_))
        ));

        let strict = "times: { input: { id: times, options: [10, 20] } }";
        assert!(matches!(
            resolve(strict, &[("times", "2")]),
            Err(ResolveError::Input(_))
        ));
    }

    #[test]
    fn custom_floats_allow_presets_and_defaults_outside_the_options() {
        let yaml = "
ratio:
  input: { id: ratio, type: float, options: [1, 2], default: 0.5, allow_custom: true }
";
        assert_eq!(resolve(yaml, &[]).unwrap(), object!("ratio" => 0.5));
        assert_eq!(
            resolve(yaml, &[("ratio", "2.5")]).unwrap(),
            object!("ratio" => 2.5)
        );
    }

    #[test]
    fn dependencies_are_resolved_first() {
        let yaml = "
c: { if: { b: 1 }, value: 1 }
b: { if: { a: 1 }, value: 1 }
a: { input: { id: a, default: 1 } }
";
        assert_eq!(
            resolve(yaml, &[]).unwrap(),
            object!("a" => 1, "b" => 1, "c" => 1)
        );
        assert_eq!(resolve(yaml, &[("a", "2")]).unwrap(), object!("a" => 2));
    }

    #[test]
    fn numeric_conditions_ignore_the_number_type() {
        let yaml = "
a: { input: { type: float, default: 1 } }
b: { if: { a: 1 }, value: true }
";
        assert_eq!(
            resolve(yaml, &[]).unwrap(),
            object!("a" => 1.0, "b" => true)
        );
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
            object!("outer" => object!("a" => true), "list" => ["x", "y"])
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
            object!("medicine" => 3)
        );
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
stage.input = { id = "stage", options = ["CE-5", "CE-6"], default = "CE-6" }
medicine = { if = { stage = "CE-6" }, input = { id = "medicine", default = 3 } }
series = { if = { stage = "CE-5" }, value = 0 }
"#;
        let json = r#"{
  "stage": { "input": { "id": "stage", "options": ["CE-5", "CE-6"], "default": "CE-6" } },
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
