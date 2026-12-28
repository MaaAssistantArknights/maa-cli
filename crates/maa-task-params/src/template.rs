//! Parameters of a task, some of which are asked for when it runs.
//!
//! `params` are passed to MaaCore as they are. `inputs` declare a question for each parameter that
//! is asked for. A parameter cannot be in both.
//!
//! ```yaml
//! params:
//!   series: 0
//!   drops: { "30012": 30 }
//! inputs:
//!   stage:
//!     id: stage                 # answered by a preset with the same id
//!     description: a stage to fight
//!     options:
//!       - CE-5
//!       - { value: CE-6, description: LMB }
//!     default_index: 2          # CE-6
//!     allow_custom: true
//!   medicine: { type: int }     # asked again until answered, an error in batch mode
//! ```
//!
//! `type` is `bool`, `int`, `float` or `string`. It can be omitted if `default` or `options` tells
//! the type. Integers are `i64`, and a float can be any JSON number. Neither a parameter nor a
//! field of an input can be `null`.
//!
//! Use `default` for a plain input. With `options`, use `default_index` instead. It counts
//! from 1 and must refer to a listed option. Reordering options can change the default.
//! Omitting the default makes an answer required.
//!
//! Presets always use the value directly. The value must match a listed option unless
//! `allow_custom: true` is set. In the terminal, choose Other to enter a custom value
//! that looks like a menu index. Other cannot be the default.
//!
//! An override has its own `params` and `inputs`, which are applied before any question is asked:
//!
//! - `params` fix a parameter. If it was an input, it is not asked for and presets do not change
//!   it.
//! - `inputs` change the given fields of an input, such as only its `default`. The type stays the
//!   same unless it is changed too. For a parameter that was not an input, they declare a new one.
//!
//! ```
//! use maa_question::Resolver;
//! use maa_task_params::{ParamsLayer, ParamsTemplate};
//! use serde_json::{Map, Value, json};
//!
//! fn layer(params: Value, inputs: Value) -> Result<ParamsLayer, Box<dyn std::error::Error>> {
//!     let params = serde_json::from_value(params)?;
//!     let inputs = serde_json::from_value(inputs)?;
//!     Ok(ParamsLayer::new(params, inputs)?)
//! }
//!
//! let task = ParamsTemplate::default().with_layer(&layer(
//!     json!({ "series": 0 }),
//!     json!({ "medicine": { "id": "medicine", "default": 0 } }),
//! )?)?;
//! let weekend = task.with_layer(&layer(json!({}), json!({ "medicine": { "default": 3 } }))?)?;
//!
//! let params: Map<String, Value> = weekend.resolve(&mut Resolver::batch())?;
//! assert_eq!(params["medicine"], 3);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use indexmap::IndexMap;
use maa_question::{Error, Resolver};
use maa_types::TaskType;
use serde_json::{Map, Value};

use crate::input::Input;

/// The `params` and `inputs` of a task, or of one of its overrides.
///
/// An override may contain only the fields of an input that it changes, so inputs are not checked
/// until the layer is applied by [`ParamsTemplate::with_layer`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParamsLayer {
    params: Map<String, Value>,
    inputs: IndexMap<String, Map<String, Value>>,
}

/// Parameters of a task before its inputs are answered.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParamsTemplate {
    params: Map<String, Value>,
    inputs: IndexMap<String, Input>,
}

/// A parameter that does not follow the format.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("`{param}`: {message}")]
pub struct ParseError {
    param: String,
    message: String,
}

impl ParseError {
    fn new(param: &str, message: impl Into<String>) -> Self {
        Self {
            param: param.to_owned(),
            message: message.into(),
        }
    }

    fn conflict(param: &str) -> Self {
        Self::new(param, "a parameter cannot be in both `params` and `inputs`")
    }
}

impl ParamsLayer {
    /// Fails if a parameter is in both maps or `null`, or if an input is wrong whatever the fields
    /// it leaves out are.
    pub fn new(params: Map<String, Value>, inputs: Map<String, Value>) -> Result<Self, ParseError> {
        if let Some(name) = params.keys().find(|name| inputs.contains_key(*name)) {
            return Err(ParseError::conflict(name));
        }
        if let Some((name, _)) = params.iter().find(|(_, value)| value.is_null()) {
            return Err(ParseError::new(name, "null is not supported"));
        }
        let inputs = inputs
            .into_iter()
            .map(|(name, input)| match input_fields(input) {
                Ok(fields) => Ok((name, fields)),
                Err(message) => Err(ParseError::new(&name, message)),
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { params, inputs })
    }

    /// Returns the ids that are written in this layer.
    pub fn input_ids(&self) -> impl Iterator<Item = &str> {
        self.inputs
            .values()
            .filter_map(|input| input.get("id")?.as_str())
    }
}

impl ParamsTemplate {
    /// Builds a template from the supplied questions.
    pub fn from_inputs(
        params: Map<String, Value>,
        inputs: impl IntoIterator<Item = (String, Input)>,
    ) -> Result<Self, ParseError> {
        let mut questions = IndexMap::new();
        for (name, mut input) in inputs {
            if params.contains_key(&name) {
                return Err(ParseError::conflict(&name));
            }
            input.set_default_description(&name);
            questions.insert(name, input);
        }
        Ok(Self {
            params,
            inputs: questions,
        })
    }

    /// Returns the template with the parameters of a layer added.
    ///
    /// Objects in `params` are merged recursively, and an input that exists already keeps the
    /// fields that the layer does not mention. Anything else is replaced, including an input by a
    /// value and the other way around. New inputs are appended.
    pub fn with_layer(&self, layer: &ParamsLayer) -> Result<Self, ParseError> {
        let mut template = self.clone();
        for (name, value) in &layer.params {
            template.inputs.shift_remove(name);
            merge(template.params.entry(name).or_insert(Value::Null), value);
        }
        for (name, fields) in &layer.inputs {
            template.params.shift_remove(name);
            let input = match template.inputs.get(name) {
                Some(input) => input.with_fields(fields),
                None => Input::parse(name, fields.clone()).map_err(|error| error.to_string()),
            };
            let input = input.map_err(|message| ParseError::new(name, message))?;
            template.inputs.insert(name.clone(), input);
        }
        Ok(template)
    }

    /// Orders questions by parameter declaration, followed by unknown parameters by name.
    pub fn sort_inputs(&mut self, kind: TaskType) {
        let rank = |name: &str| {
            crate::known(kind)
                .position(|(key, _)| key == name)
                .unwrap_or(usize::MAX)
        };
        self.inputs
            .sort_unstable_by(|a, _, b, _| rank(a).cmp(&rank(b)).then_with(|| a.cmp(b)));
    }

    /// Returns the parameters that are not asked for.
    pub fn params(&self) -> &Map<String, Value> {
        &self.params
    }

    /// Returns the parameters that are asked for, in this order.
    pub fn inputs(&self) -> impl Iterator<Item = (&str, &Input)> {
        self.inputs
            .iter()
            .map(|(name, input)| (name.as_str(), input))
    }

    /// Asks for a single input before the others.
    ///
    /// The answer becomes one of the [`params`](Self::params), so that it is not asked for again.
    /// Does nothing if the parameter is not an input.
    pub fn resolve_input(&mut self, name: &str, resolver: &mut Resolver<'_>) -> Result<(), Error> {
        if let Some(input) = self.inputs.get(name) {
            let answer = input.resolve(resolver)?;
            self.inputs.shift_remove(name);
            self.params.insert(name.to_owned(), answer);
        }
        Ok(())
    }

    /// Asks for the inputs in order and returns all parameters.
    ///
    /// Each call evaluates the template independently using the supplied resolver.
    pub fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<Map<String, Value>, Error> {
        let mut params = self.params.clone();
        for (name, input) in &self.inputs {
            params.insert(name.clone(), input.resolve(resolver)?);
        }
        Ok(params)
    }
}

pub(crate) fn input_fields(input: Value) -> Result<Map<String, Value>, String> {
    let Value::Object(fields) = input else {
        return Err("an input must be an object, such as `{ default: 1 }`".to_owned());
    };
    if let Some((field, _)) = fields.iter().find(|(_, value)| value.is_null()) {
        return Err(format!("`{field}` cannot be null"));
    }
    // Presets are given as `id=answer` on the command line.
    if let Some(id) = fields.get("id").and_then(Value::as_str)
        && (id.is_empty() || id.trim() != id || id.contains('='))
    {
        return Err("`id` cannot be empty, contain `=`, or start or end with a space".to_owned());
    }
    Ok(fields)
}

/// Merges objects recursively and replaces any other value.
fn merge(current: &mut Value, new: &Value) {
    match (current, new) {
        (Value::Object(current), Value::Object(new)) => {
            for (name, value) in new {
                merge(current.entry(name).or_insert(Value::Null), value);
            }
        }
        (current, new) => *current = new.clone(),
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::io;

    use serde::Deserialize;
    use serde_json::json;

    use super::*;

    fn layer(yaml: &str) -> Result<ParamsLayer, ParseError> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawLayer {
            #[serde(default)]
            params: Map<String, Value>,
            #[serde(default)]
            inputs: Map<String, Value>,
        }
        let RawLayer { params, inputs } = yaml_serde::from_str(yaml).unwrap();
        ParamsLayer::new(params, inputs)
    }

    /// Applies layers separated by `---`.
    fn try_parse(yaml: &str) -> Result<ParamsTemplate, ParseError> {
        yaml.split("---")
            .try_fold(ParamsTemplate::default(), |template, yaml| {
                template.with_layer(&layer(yaml)?)
            })
    }

    fn parse(yaml: &str) -> ParamsTemplate {
        try_parse(yaml).unwrap()
    }

    fn batch(answers: &[(&str, &str)]) -> Resolver<'static> {
        let answers = answers
            .iter()
            .map(|(id, answer)| (id.to_string(), answer.to_string()))
            .collect();
        Resolver::batch().with_presets(answers)
    }

    fn resolve(yaml: &str, answers: &[(&str, &str)]) -> Result<Value, Error> {
        parse(yaml).resolve(&mut batch(answers)).map(Value::Object)
    }

    fn prompt(template: &ParamsTemplate, input: &str) -> Result<Value, Error> {
        template
            .resolve(&mut Resolver::io(&mut input.as_bytes(), &mut io::sink()))
            .map(Value::Object)
    }

    const FIGHT: &str = "
params: { series: 0 }
inputs:
  stage: { id: stage, options: [CE-5, CE-6], default_index: 2 }
  medicine: { id: medicine, default: 3 }
";

    #[test]
    fn params_are_plain_data() {
        let params = json!({
            "stage": "CE-6",
            "select": [4, 5, null],
            "recruitment_time": {"3": 540, "4": null},
            "input": {"type": "int"},
            "if": {"stage": "CE-6"},
            "default": 1,
            "nested": {"input": {"default": 2}, "if": {"a": 1}, "value": 1},
        });
        assert_eq!(resolve(&format!("params: {params}"), &[]).unwrap(), params);
    }

    #[test]
    fn inputs_are_asked_for_in_order() {
        let template = parse("inputs: { z: { type: int }, a: { type: int }, m: { type: int } }");
        assert_eq!(
            prompt(&template, "1\n2\n3\n").unwrap(),
            json!({"z": 1, "a": 2, "m": 3})
        );
    }

    #[test]
    fn shared_template_resolves_independently_for_each_preset_map() {
        let template = parse(FIGHT);
        let mut first = batch(&[("stage", "CE-5")]);
        let mut second = batch(&[("medicine", "4")]);

        assert_eq!(
            Value::Object(template.resolve(&mut first).unwrap()),
            json!({"series": 0, "stage": "CE-5", "medicine": 3})
        );
        assert_eq!(
            Value::Object(template.resolve(&mut second).unwrap()),
            json!({"series": 0, "stage": "CE-6", "medicine": 4})
        );
    }

    #[test]
    fn presets_can_be_mixed_with_questions() {
        let answers = [("stage".to_owned(), "CE-5".to_owned())].into();
        let mut input = "4\n".as_bytes();
        let mut output = io::sink();
        let mut resolver = Resolver::io(&mut input, &mut output).with_presets(answers);
        assert_eq!(
            Value::Object(parse(FIGHT).resolve(&mut resolver).unwrap()),
            json!({"series": 0, "stage": "CE-5", "medicine": 4})
        );
    }

    #[test]
    fn custom_integers_are_distinct_from_menu_indices() {
        let yaml = "inputs: { times: { id: times, options: [10, 20], allow_custom: true } }";
        let template = parse(yaml);
        for (input, expected) in [("2\n", 20), ("3\n2\n", 2)] {
            assert_eq!(
                prompt(&template, input).unwrap(),
                json!({"times": expected})
            );
        }
        assert_eq!(
            resolve(yaml, &[("times", "2")]).unwrap(),
            json!({"times": 2})
        );
        assert!(resolve(yaml, &[("times", "2.5")]).is_err());

        let strict = "inputs: { times: { id: times, options: [10, 20] } }";
        assert!(resolve(strict, &[]).is_err());
        assert!(matches!(
            resolve(strict, &[("times", "2")]),
            Err(Error::InvalidPreset { id, .. }) if id == "times"
        ));
    }

    #[test]
    fn default_index_and_preset_values_are_independent() {
        let yaml = "inputs: { n: { id: n, options: [2, 3], default_index: 2 } }";
        assert_eq!(resolve(yaml, &[]).unwrap()["n"], 3);
        assert_eq!(prompt(&parse(yaml), "\n").unwrap()["n"], 3);
        assert_eq!(resolve(yaml, &[("n", "2")]).unwrap()["n"], 2);
    }

    #[test]
    fn floats_accept_any_json_number() {
        let yaml = "inputs: { ratio: { id: ratio, type: float, default: 1 } }";
        assert_eq!(resolve(yaml, &[]).unwrap(), json!({"ratio": 1}));
        assert_eq!(
            resolve(yaml, &[("ratio", "2.5")]).unwrap(),
            json!({"ratio": 2.5})
        );
        assert_eq!(
            prompt(&parse(yaml), "NaN\n0.5\n").unwrap(),
            json!({"ratio": 0.5})
        );
    }

    #[test]
    fn missing_answer_is_an_error_in_batch_mode() {
        assert_eq!(
            resolve("inputs: { medicine: { type: int } }", &[])
                .unwrap_err()
                .to_string(),
            "No default answer for question `medicine`"
        );
    }

    #[test]
    fn params_of_a_layer_are_merged() {
        let yaml = "
params: { series: 0, select: [4, 5], drops: { a: 1, b: 2 } }
---
params: { select: [3], drops: { b: 3, c: 4 }, stone: 1 }
";
        assert_eq!(
            resolve(yaml, &[]).unwrap(),
            json!({"series": 0, "select": [3], "drops": {"a": 1, "b": 3, "c": 4}, "stone": 1})
        );
    }

    #[test]
    fn a_layer_changes_single_fields_of_an_input() {
        let yaml = format!(
            "{FIGHT}---
inputs: {{ medicine: {{ default: 5 }}, stage: {{ default_index: 1 }} }}"
        );
        assert_eq!(
            resolve(&yaml, &[]).unwrap(),
            json!({"series": 0, "stage": "CE-5", "medicine": 5})
        );
        assert_eq!(
            resolve(&yaml, &[("stage", "CE-6"), ("medicine", "1")]).unwrap(),
            json!({"series": 0, "stage": "CE-6", "medicine": 1})
        );
        assert_eq!(
            prompt(&parse(&yaml), "2\n1\n").unwrap(),
            json!({"series": 0, "stage": "CE-6", "medicine": 1})
        );
    }

    #[test]
    fn a_layer_replaces_inputs_by_values_and_values_by_inputs() {
        let yaml = format!(
            "{FIGHT}---
params: {{ stage: '' }}
inputs: {{ series: {{ id: series, default: 1 }} }}"
        );
        let template = parse(&yaml);
        assert!(template.params().keys().eq(["stage"]));
        assert!(
            template
                .inputs()
                .map(|(name, _)| name)
                .eq(["medicine", "series"])
        );
        assert_eq!(
            prompt(&template, "4\n6\n").unwrap(),
            json!({"stage": "", "medicine": 4, "series": 6})
        );
        assert_eq!(
            resolve(&yaml, &[("stage", "CE-5")]).unwrap(),
            json!({"stage": "", "medicine": 3, "series": 1})
        );
    }

    #[test]
    fn an_input_can_return_after_it_was_replaced_by_a_value() {
        let yaml = "
inputs: { a: { id: a, default: 1 } }
---
params: { a: 2 }
---
inputs: { a: { type: string, default: x } }
";
        assert_eq!(resolve(yaml, &[("a", "3")]).unwrap(), json!({"a": "x"}));
    }

    #[test]
    fn incompatible_changes_of_an_input() {
        let select_fields = "expected one of `id`, `description`, `options`, `default_index`, \
                             `allow_custom`";
        for (original, change, expected) in [
            (
                "{ default: 1 }",
                "{ default: x }",
                "\"int\" input like this: invalid type: string \"x\", expected i64",
            ),
            (
                "{ default: 1 }",
                "{ default: 0.5 }",
                "\"int\" input like this: invalid type: floating point `0.5`, expected i64",
            ),
            (
                "{ default: 1 }",
                "{ type: string }",
                "\"int\" input like this: invalid type: integer `1`, expected a string",
            ),
            (
                "{ default: x }",
                "{ options: [x, y] }",
                &format!("\"string\" input like this: unknown field `default`, {select_fields}"),
            ),
            (
                "{ options: [x, y] }",
                "{ default: x }",
                &format!("\"string\" input like this: unknown field `default`, {select_fields}"),
            ),
            (
                "{ options: [1, 2], default_index: 2 }",
                "{ options: [3] }",
                "\"int\" input like this: `default_index` must be the position of an option",
            ),
        ] {
            let yaml = format!("inputs: {{ a: {original} }}\n---\ninputs: {{ a: {change} }}");
            assert_eq!(
                try_parse(&yaml).unwrap_err().to_string(),
                format!("`a`: cannot change the {expected}")
            );
        }
        let yaml = "params: { a: 1 }\n---\ninputs: { a: { id: a } }";
        assert_eq!(
            try_parse(yaml).unwrap_err().to_string(),
            "`a`: missing field `type`"
        );
    }

    #[test]
    fn invalid_layers() {
        for (yaml, expected) in [
            ("params: { a: null }", "null is not supported"),
            (
                "{ params: { a: 1 }, inputs: { a: { default: 1 } } }",
                "a parameter cannot be in both `params` and `inputs`",
            ),
            (
                "inputs: { a: 1 }",
                "an input must be an object, such as `{ default: 1 }`",
            ),
            (
                "inputs: { a: null }",
                "an input must be an object, such as `{ default: 1 }`",
            ),
            (
                "inputs: { a: { type: int, default: null } }",
                "`default` cannot be null",
            ),
            (
                "inputs: { a: { id: '' } }",
                "`id` cannot be empty, contain `=`, or start or end with a space",
            ),
            (
                "inputs: { a: { id: 'a=b' } }",
                "`id` cannot be empty, contain `=`, or start or end with a space",
            ),
            (
                "inputs: { a: { id: ' a' } }",
                "`id` cannot be empty, contain `=`, or start or end with a space",
            ),
        ] {
            assert_eq!(
                layer(yaml).unwrap_err().to_string(),
                format!("`a`: {expected}")
            );
        }
        assert_eq!(
            try_parse("inputs: { a: {} }").unwrap_err().to_string(),
            "`a`: missing field `type`"
        );
    }

    #[test]
    fn layers_list_the_ids_they_contain() {
        let layer = layer("inputs: { a: { id: x }, b: { default: 1 }, c: { id: y } }").unwrap();
        assert_eq!(layer.input_ids().collect::<Vec<_>>(), ["x", "y"]);
    }
}
