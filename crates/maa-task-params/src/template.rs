use std::collections::BTreeSet;

use indexmap::IndexMap;
use maa_question::Resolver;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::input::Input;

/// Parameters of a task before inputs and conditions are resolved.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(try_from = "Map<String, Value>")]
pub struct ParamsTemplate(IndexMap<String, Param>);

#[derive(Debug, Clone, PartialEq)]
struct Param {
    /// Expected values of other parameters.
    condition: Map<String, Value>,
    value: ParamValue,
}

#[derive(Debug, Clone, PartialEq)]
enum ParamValue {
    Literal(Value),
    Input(Input),
}

/// A parameter written with `input` or `if`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawParam {
    #[serde(default)]
    r#if: Map<String, Value>,
    input: Option<Map<String, Value>>,
    value: Option<Value>,
}

/// A parameter that does not follow the format.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("`{param}`: {message}")]
pub struct ParseError {
    param: String,
    message: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ResolveError {
    #[error("`{param}` depends on `{dependency}`, which does not exist")]
    UnknownDependency { param: String, dependency: String },
    #[error("the condition of `{0}` leads to a cycle")]
    CircularDependency(String),
    #[error("Failed to get an input value")]
    Input(#[from] maa_question::Error),
}

impl TryFrom<Map<String, Value>> for ParamsTemplate {
    type Error = ParseError;

    fn try_from(params: Map<String, Value>) -> Result<Self, ParseError> {
        params
            .into_iter()
            .map(|(name, value)| match Param::parse(&name, value) {
                Ok(param) => Ok((name, param)),
                Err(message) => Err(ParseError {
                    param: name,
                    message,
                }),
            })
            .collect::<Result<_, _>>()
            .map(Self)
    }
}

impl Param {
    fn parse(name: &str, value: Value) -> Result<Self, String> {
        if value.is_null() {
            return Err("null is not supported".to_owned());
        }
        if value.get("input").is_none() && value.get("if").is_none() {
            return Ok(Self {
                condition: Map::new(),
                value: ParamValue::Literal(value),
            });
        }

        let raw: RawParam = serde_json::from_value(value).map_err(|error| error.to_string())?;
        let is_scalar =
            |value: &Value| value.is_boolean() || value.is_number() || value.is_string();
        if let Some((other, _)) = raw.r#if.iter().find(|(_, value)| !is_scalar(value)) {
            return Err(format!(
                "`if` can only compare `{other}` with a single value"
            ));
        }
        let value = match (raw.input, raw.value) {
            (Some(input), None) => Input::parse(name, input)
                .map(ParamValue::Input)
                .map_err(|error| error.to_string())?,
            (None, Some(value)) => ParamValue::Literal(value),
            _ => return Err("expected either `input` or `value`".to_owned()),
        };
        Ok(Self {
            condition: raw.r#if,
            value,
        })
    }
}

impl ParamsTemplate {
    /// Returns the ids of all inputs, including those whose condition may not be met.
    pub fn input_ids(&self) -> BTreeSet<&str> {
        self.0
            .values()
            .filter_map(|param| match &param.value {
                ParamValue::Literal(_) => None,
                ParamValue::Input(input) => input.id(),
            })
            .collect()
    }

    /// Resolves the template to a JSON object, omitting parameters whose condition is not met.
    ///
    /// Each call evaluates the template independently using the supplied resolver.
    /// A parameter is resolved after those it depends on. An omitted parameter does not meet any
    /// condition.
    pub fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<Map<String, Value>, ResolveError> {
        let mut resolved = Map::with_capacity(self.0.len());
        for (name, param) in self.dependency_order()? {
            let mut condition = param.condition.iter();
            if condition.all(|(other, expected)| resolved.get(other) == Some(expected)) {
                let value = match &param.value {
                    ParamValue::Literal(value) => value.clone(),
                    ParamValue::Input(input) => input.resolve(resolver)?,
                };
                resolved.insert(name.to_owned(), value);
            }
        }
        Ok(resolved)
    }

    /// Moves parameters behind those they depend on, otherwise keeping their order.
    fn dependency_order(&self) -> Result<Vec<(&str, &Param)>, ResolveError> {
        let mut pending: Vec<_> = self.0.iter().map(|(k, v)| (k.as_str(), v)).collect();
        for (name, param) in &pending {
            if let Some(dependency) = param.condition.keys().find(|k| !self.0.contains_key(*k)) {
                return Err(ResolveError::UnknownDependency {
                    param: (*name).to_owned(),
                    dependency: dependency.clone(),
                });
            }
        }

        let mut order = Vec::with_capacity(pending.len());
        while !pending.is_empty() {
            let is_pending = |name: &String| pending.iter().any(|(other, _)| other == name);
            let is_ready = |(_, param): &(_, &Param)| !param.condition.keys().any(is_pending);
            match pending.iter().position(is_ready) {
                Some(next) => order.push(pending.remove(next)),
                None => return Err(ResolveError::CircularDependency(pending[0].0.to_owned())),
            }
        }
        Ok(order)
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
    fn prompts_follow_source_order_after_dependencies() -> Result<(), ResolveError> {
        let template = parse(
            "
z: { if: { a: 1 }, input: { type: int } }
y: { input: { type: int } }
a: { input: { type: int } }
",
        );
        assert_eq!(
            prompt(&template, "3\n1\n2\n")?,
            json!({"y": 3, "a": 1, "z": 2})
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
    fn invalid_float_answers_are_asked_again() -> Result<(), ResolveError> {
        let template = parse("ratio: { input: { type: float } }");
        assert_eq!(prompt(&template, "NaN\n0.5\n")?, json!({"ratio": 0.5}));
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
    fn lists_and_objects_are_plain_data() {
        let yaml = "a: [{ input: { default: 1 } }]\nb: { c: { if: { d: 1 }, value: 1 } }";
        assert_eq!(
            resolve(yaml, &[]).unwrap(),
            json!({
                "a": [{"input": {"default": 1}}],
                "b": {"c": {"if": {"d": 1}, "value": 1}},
            })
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
    fn input_ids_include_unmet_params() {
        let yaml = "
a: { if: { b: 1 }, input: { id: x, default: 1 } }
b: 2
c: { input: { id: y, default: 1 } }
d: { input: { default: 1 } }
";
        assert_eq!(parse(yaml).input_ids(), BTreeSet::from(["x", "y"]));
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

    #[test]
    fn invalid_params() {
        for (yaml, expected) in [
            ("a: null", "`a`: null is not supported"),
            (
                "a: { input: 3 }",
                "`a`: invalid type: integer `3`, expected a map",
            ),
            (
                "a: { input: { default: 1 }, default: 1 }",
                "`a`: unknown field `default`, expected one of `if`, `input`, `value`",
            ),
            (
                "a: { if: { b: 1 } }",
                "`a`: expected either `input` or `value`",
            ),
            (
                "a: { input: { default: 1 }, value: 1 }",
                "`a`: expected either `input` or `value`",
            ),
            (
                "a: { if: { b: [1] }, value: 1 }",
                "`a`: `if` can only compare `b` with a single value",
            ),
            ("a: { input: {} }", "`a`: missing field `type`"),
        ] {
            let error = yaml_serde::from_str::<ParamsTemplate>(yaml).unwrap_err();
            assert_eq!(error.to_string(), expected);
        }
    }
}
