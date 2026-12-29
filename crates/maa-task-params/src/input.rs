use std::{fmt, str::FromStr};

use maa_question::{Confirm, Error, Inquiry, Resolver, Select};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{DeserializeOwned, Error as _},
};
use serde_json::{Map, Number, Value};

use crate::{BoundedInt, Threshold};

fn input_fields(input: Value) -> Result<Map<String, Value>, String> {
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

/// The type of the answer to an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputType {
    Bool,
    Int,
    Float,
    String,
}

macro_rules! input_tags {
    ($($name:ident => $variant:ident),*) => {
        $(
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
            #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
            #[serde(rename_all = "lowercase")]
            pub enum $name {
                $variant,
            }
        )*
    };
}

input_tags!(BoolTag => Bool, IntTag => Int, FloatTag => Float, StringTag => String);

/// A question with an optional explicit answer type.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(transform = crate::schema::question))]
#[serde(deny_unknown_fields)]
pub struct Tagged<K, Q> {
    /// Can be omitted when the default or options tell the type.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(required))]
    pub kind: Option<K>,
    /// The fields of the question.
    #[serde(flatten)]
    pub question: Q,
}

impl<'de, K: DeserializeOwned, Q: DeserializeOwned> Deserialize<'de> for Tagged<K, Q> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let fields = input_fields(Value::deserialize(deserializer)?).map_err(D::Error::custom)?;
        Self::from_fields(fields).map_err(D::Error::custom)
    }
}

impl<K: DeserializeOwned, Q: DeserializeOwned> Tagged<K, Q> {
    fn from_fields(mut fields: Map<String, Value>) -> serde_json::Result<Self> {
        let kind = fields
            .remove("type")
            .map(serde_json::from_value)
            .transpose()?;
        if kind.is_none() {
            let inferred = infer_type(&fields)
                .ok_or_else(|| <serde_json::Error as serde::de::Error>::missing_field("type"))?;
            K::deserialize(serde_json::to_value(inferred)?)?;
        }
        let question = serde_json::from_value(fields.into())?;
        Ok(Self { kind, question })
    }
}

/// A free-form question or a selection.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum Ask<K, T> {
    Inquiry(Tagged<K, Inquiry<T>>),
    Select(Tagged<K, Select<T>>),
}

// Serde's untagged fallback would hide the field that failed validation.
impl<'de, K: DeserializeOwned, T: DeserializeOwned> Deserialize<'de> for Ask<K, T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let fields = input_fields(Value::deserialize(deserializer)?).map_err(D::Error::custom)?;
        Self::from_fields(fields).map_err(D::Error::custom)
    }
}

impl<K: DeserializeOwned, T: DeserializeOwned> Ask<K, T> {
    fn from_fields(fields: Map<String, Value>) -> serde_json::Result<Self> {
        if fields.contains_key("options") {
            Tagged::from_fields(fields).map(Self::Select)
        } else {
            Tagged::from_fields(fields).map(Self::Inquiry)
        }
    }
}

/// A parameter type for which the CLI can ask a question.
pub trait InputSpec {
    /// The declaration of the question.
    type Fields;
}

/// The declaration of a question for `T`.
pub type InputFields<T> = <T as InputSpec>::Fields;

impl InputSpec for bool {
    type Fields = Tagged<BoolTag, Confirm>;
}
impl InputSpec for i64 {
    type Fields = Ask<IntTag, i64>;
}
impl InputSpec for String {
    type Fields = Ask<StringTag, String>;
}
impl InputSpec for crate::TaskPath {
    type Fields = Ask<StringTag, Self>;
}
impl InputSpec for i32 {
    type Fields = Ask<IntTag, i32>;
}
impl InputSpec for Threshold {
    type Fields = ThresholdInput;
}

/// A numeric parameter accepts integer and floating-point questions.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum ThresholdInput {
    Int(InputFields<BoundedInt<0, 1>>),
    Float(Ask<FloatTag, Threshold>),
}

impl<'de> Deserialize<'de> for ThresholdInput {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let fields = input_fields(Value::deserialize(deserializer)?).map_err(D::Error::custom)?;
        match input_type(&fields).map_err(D::Error::custom)? {
            InputType::Int => Ask::from_fields(fields).map(Self::Int),
            InputType::Float => Ask::from_fields(fields).map(Self::Float),
            _ => return Err(D::Error::custom("expected an int or float question")),
        }
        .map_err(D::Error::custom)
    }
}

/// A question for a parameter unknown to this version of maa-cli.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum AnyInput {
    Bool(InputFields<bool>),
    Int(InputFields<i64>),
    Float(Ask<FloatTag, Number>),
    String(InputFields<String>),
}

impl<'de> Deserialize<'de> for AnyInput {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let fields = input_fields(Value::deserialize(deserializer)?).map_err(D::Error::custom)?;
        Self::parse(fields).map_err(D::Error::custom)
    }
}

impl AnyInput {
    fn parse(fields: Map<String, Value>) -> serde_json::Result<Self> {
        match input_type(&fields)? {
            InputType::Bool => Tagged::from_fields(fields).map(Self::Bool),
            InputType::Int => Ask::from_fields(fields).map(Self::Int),
            InputType::Float => Ask::from_fields(fields).map(Self::Float),
            InputType::String => Ask::from_fields(fields).map(Self::String),
        }
    }

    pub(crate) fn set_default_description(&mut self, name: &str) {
        match self {
            Self::Bool(input) => input.question.set_default_description(name),
            Self::Int(ask) => ask.set_default_description(name),
            Self::Float(ask) => ask.set_default_description(name),
            Self::String(ask) => ask.set_default_description(name),
        }
    }

    /// Returns the type of the answer.
    pub fn answer_type(&self) -> InputType {
        match self {
            Self::Bool(_) => InputType::Bool,
            Self::Int(_) => InputType::Int,
            Self::Float(_) => InputType::Float,
            Self::String(_) => InputType::String,
        }
    }

    /// Returns the id by which presets answer the input.
    pub fn id(&self) -> Option<&str> {
        match self {
            Self::Bool(input) => input.question.id(),
            Self::Int(ask) => ask.id(),
            Self::Float(ask) => ask.id(),
            Self::String(ask) => ask.id(),
        }
    }

    pub(crate) fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<Value, Error> {
        Ok(match self {
            Self::Bool(input) => input.question.resolve(resolver)?.into(),
            Self::Int(ask) => ask.resolve(resolver)?.into(),
            Self::Float(ask) => ask.resolve(resolver)?.into(),
            Self::String(ask) => ask.resolve(resolver)?.into(),
        })
    }
}

impl Tagged<BoolTag, Confirm> {
    pub(crate) fn set_default_description(&mut self, name: &str) {
        self.question.set_default_description(name);
    }

    pub(crate) fn id(&self) -> Option<&str> {
        self.question.id()
    }

    pub(crate) fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<bool, Error> {
        self.question.resolve(resolver)
    }
}

impl ThresholdInput {
    pub(crate) fn set_default_description(&mut self, name: &str) {
        match self {
            Self::Int(input) => input.set_default_description(name),
            Self::Float(input) => input.set_default_description(name),
        }
    }

    pub(crate) fn id(&self) -> Option<&str> {
        match self {
            Self::Int(input) => input.id(),
            Self::Float(input) => input.id(),
        }
    }

    pub(crate) fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<Threshold, Error> {
        match self {
            Self::Int(input) => input.resolve(resolver).map(Threshold::from),
            Self::Float(input) => input.resolve(resolver),
        }
    }
}

impl<K, T> Ask<K, T> {
    pub(crate) fn set_default_description(&mut self, name: &str) {
        match self {
            Self::Inquiry(input) => input.question.set_default_description(name),
            Self::Select(input) => input.question.set_default_description(name),
        }
    }

    pub(crate) fn id(&self) -> Option<&str> {
        match self {
            Self::Inquiry(input) => input.question.id(),
            Self::Select(input) => input.question.id(),
        }
    }

    pub(crate) fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<T, Error>
    where
        T: Clone + fmt::Display + FromStr<Err: fmt::Display> + PartialEq,
    {
        match self {
            Self::Inquiry(input) => input.question.resolve(resolver),
            Self::Select(input) => input.question.resolve(resolver),
        }
    }
}

fn input_type(fields: &Map<String, Value>) -> serde_json::Result<InputType> {
    match fields.get("type") {
        Some(value) => InputType::deserialize(value),
        None => infer_type(fields)
            .ok_or_else(|| <serde_json::Error as serde::de::Error>::missing_field("type")),
    }
}

/// Infers the type from the default or the options. Numbers are floats if any of them is one.
fn infer_type(fields: &Map<String, Value>) -> Option<InputType> {
    let options = fields.get("options").and_then(Value::as_array);
    let options = options.into_iter().flatten();
    let options = options.map(|option| option.get("value").unwrap_or(option));
    let mut values = fields.get("default").into_iter().chain(options);
    match values.next()? {
        Value::Bool(_) => Some(InputType::Bool),
        Value::Number(n) if n.is_f64() || values.any(Value::is_f64) => Some(InputType::Float),
        Value::Number(_) => Some(InputType::Int),
        Value::String(_) => Some(InputType::String),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn parse(yaml: &str) -> serde_json::Result<AnyInput> {
        serde_json::from_value(yaml_serde::from_str(yaml).unwrap())
    }

    #[test]
    fn type_is_inferred() {
        for (input, expected) in [
            ("{ default: true }", InputType::Bool),
            ("{ default: 1 }", InputType::Int),
            ("{ default: 0.5 }", InputType::Float),
            ("{ default: x }", InputType::String),
            ("{ options: [1, 2] }", InputType::Int),
            ("{ options: [1, 0.5] }", InputType::Float),
            ("{ options: [{ value: CE-5 }, CE-6] }", InputType::String),
            ("{ type: float, default: 1 }", InputType::Float),
            ("{ type: string }", InputType::String),
        ] {
            assert_eq!(parse(input).unwrap().answer_type(), expected, "{input}");
        }
    }

    #[test]
    fn invalid_inputs() {
        for (input, expected) in [
            ("{ description: x }", "missing field `type`"),
            (
                "{ type: number }",
                "unknown variant `number`, expected one of `bool`, `int`, `float`, `string`",
            ),
            (
                "{ type: int, default: x }",
                "invalid type: string \"x\", expected i64",
            ),
            (
                "{ options: [true] }",
                "unknown field `options`, expected one of `id`, `description`, `default`",
            ),
            (
                "{ default: 1, allow_custom: true }",
                "unknown field `allow_custom`, expected one of `id`, `description`, `default`",
            ),
            (
                "{ options: [1, 2], default: 2 }",
                "unknown field `default`, expected one of `id`, `description`, `options`, \
                 `default_index`, `allow_custom`",
            ),
        ] {
            assert_eq!(parse(input).unwrap_err().to_string(), expected, "{input}");
        }
    }
}
