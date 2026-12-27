use std::{fmt, num::NonZeroUsize, str::FromStr};

use maa_question::{Choice, Confirm, Error, Inquiry, Resolver, Select};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{DeserializeOwned, Error as _},
};
use serde_json::{Map, Number, Value};

use crate::template::input_fields;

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
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(transform = crate::schema::question::<CHANGE>))]
#[serde(deny_unknown_fields)]
pub struct Tagged<K, Q, const CHANGE: bool> {
    /// Can be omitted when the default or options tell the type.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(required))]
    pub kind: Option<K>,
    /// The fields of the question or the fields changed by an override.
    #[serde(flatten)]
    pub question: Q,
}

impl<'de, K: DeserializeOwned, Q: DeserializeOwned, const CHANGE: bool> Deserialize<'de>
    for Tagged<K, Q, CHANGE>
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let fields = input_fields(Value::deserialize(deserializer)?).map_err(D::Error::custom)?;
        Self::from_fields(fields).map_err(D::Error::custom)
    }
}

impl<K: DeserializeOwned, Q: DeserializeOwned, const CHANGE: bool> Tagged<K, Q, CHANGE> {
    fn from_fields(mut fields: Map<String, Value>) -> serde_json::Result<Self> {
        let kind = fields
            .remove("type")
            .map(serde_json::from_value)
            .transpose()?;
        if !CHANGE && kind.is_none() {
            let inferred = infer_type(&fields)
                .ok_or_else(|| <serde_json::Error as serde::de::Error>::missing_field("type"))?;
            K::deserialize(Value::from(inferred))?;
        }
        let question = serde_json::from_value(fields.into())?;
        Ok(Self { kind, question })
    }
}

/// The fields an override can change in a selection. The complete selection is checked after
/// merging.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SelectionChange<T> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    pub options: Option<Vec<Choice<T>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_index: Option<NonZeroUsize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_custom: Option<bool>,
}

/// A free-form question or a selection. An override may change a selection without specifying its
/// options.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum Ask<K, T, S, const CHANGE: bool> {
    Inquiry(Tagged<K, Inquiry<T>, CHANGE>),
    Select(Tagged<K, S, CHANGE>),
}

// Serde's untagged fallback would hide the field that failed validation.
impl<'de, K: DeserializeOwned, T: DeserializeOwned, S: DeserializeOwned, const CHANGE: bool>
    Deserialize<'de> for Ask<K, T, S, CHANGE>
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let fields = input_fields(Value::deserialize(deserializer)?).map_err(D::Error::custom)?;
        Self::from_fields(fields).map_err(D::Error::custom)
    }
}

impl<K: DeserializeOwned, T: DeserializeOwned, S: DeserializeOwned, const CHANGE: bool>
    Ask<K, T, S, CHANGE>
{
    fn from_fields(fields: Map<String, Value>) -> serde_json::Result<Self> {
        if CHANGE
            && fields
                .get("options")
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
        {
            return Err(serde::de::Error::custom("`options` cannot be empty"));
        }
        if fields.contains_key("options")
            || (CHANGE
                && (fields.contains_key("default_index") || fields.contains_key("allow_custom")))
        {
            Tagged::from_fields(fields).map(Self::Select)
        } else {
            Tagged::from_fields(fields).map(Self::Inquiry)
        }
    }
}

/// A parameter type for which the CLI can ask a question.
pub trait InputSpec<const CHANGE: bool> {
    /// A complete declaration or the fields an override can change.
    type Fields;
}

/// The declaration of a question for `T`, or its partial override when `CHANGE` is true.
pub type InputFields<T, const CHANGE: bool> = <T as InputSpec<CHANGE>>::Fields;

macro_rules! inputs {
    ($change:literal, $select:ident, $numeric:ident, $any:ident) => {
        impl InputSpec<$change> for bool {
            type Fields = Tagged<BoolTag, Confirm, $change>;
        }
        impl InputSpec<$change> for i64 {
            type Fields = Ask<IntTag, i64, $select<i64>, $change>;
        }
        impl InputSpec<$change> for String {
            type Fields = Ask<StringTag, String, $select<String>, $change>;
        }
        impl InputSpec<$change> for Number {
            type Fields = $numeric;
        }

        /// A numeric parameter accepts integer and floating-point questions.
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(untagged)]
        pub enum $numeric {
            Int(InputFields<i64, $change>),
            Float(Ask<FloatTag, Number, $select<Number>, $change>),
        }

        /// The possible inputs for a parameter unknown to this version of maa-cli.
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(untagged)]
        pub enum $any {
            Bool(InputFields<bool, $change>),
            Int(InputFields<i64, $change>),
            Float(Ask<FloatTag, Number, $select<Number>, $change>),
            String(InputFields<String, $change>),
        }
    };
}

inputs!(false, Select, NumberInput, AnyInput);
inputs!(true, SelectionChange, NumberChange, AnyChange);

/// A question ready to be answered.
pub type Input = AnyInput;

impl From<Tagged<BoolTag, Confirm, false>> for AnyInput {
    fn from(input: Tagged<BoolTag, Confirm, false>) -> Self {
        Self::Bool(input)
    }
}

impl From<Ask<IntTag, i64, Select<i64>, false>> for AnyInput {
    fn from(input: InputFields<i64, false>) -> Self {
        Self::Int(input)
    }
}

impl From<Ask<StringTag, String, Select<String>, false>> for AnyInput {
    fn from(input: InputFields<String, false>) -> Self {
        Self::String(input)
    }
}

impl From<NumberInput> for AnyInput {
    fn from(input: NumberInput) -> Self {
        match input {
            NumberInput::Int(input) => Self::Int(input),
            NumberInput::Float(input) => Self::Float(input),
        }
    }
}

impl AnyInput {
    /// Fills in the type and description and reports errors in the selected question.
    pub(crate) fn parse(name: &str, mut fields: Map<String, Value>) -> serde_json::Result<Self> {
        fields.entry("description").or_insert_with(|| name.into());
        if !fields.contains_key("type")
            && let Some(inferred) = infer_type(&fields)
        {
            fields.insert("type".to_owned(), inferred.into());
        }
        let Some(kind) = fields.get("type") else {
            return Err(serde::de::Error::missing_field("type"));
        };
        match InputType::deserialize(kind)? {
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

    /// Replaces only the supplied fields, keeping the original type unless explicitly changed.
    pub(crate) fn with_fields(&self, changes: &Map<String, Value>) -> Result<Self, String> {
        let Value::Object(mut fields) =
            serde_json::to_value(self).map_err(|err| err.to_string())?
        else {
            unreachable!("all questions serialize as objects")
        };
        let kind = serde_json::json!(self.answer_type());
        fields.entry("type").or_insert_with(|| kind.clone());
        fields.extend(changes.clone());
        Self::parse("", fields)
            .map_err(|error| format!("cannot change the {kind} input like this: {error}"))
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

impl<K, T> Ask<K, T, Select<T>, false> {
    fn set_default_description(&mut self, name: &str) {
        match self {
            Self::Inquiry(input) => input.question.set_default_description(name),
            Self::Select(input) => input.question.set_default_description(name),
        }
    }

    fn id(&self) -> Option<&str> {
        match self {
            Self::Inquiry(input) => input.question.id(),
            Self::Select(input) => input.question.id(),
        }
    }

    fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<T, Error>
    where
        T: Clone + fmt::Display + FromStr<Err: fmt::Display> + PartialEq,
    {
        match self {
            Self::Inquiry(input) => input.question.resolve(resolver),
            Self::Select(input) => input.question.resolve(resolver),
        }
    }
}

/// Infers the type from the default or the options. Numbers are floats if any of them is one.
fn infer_type(fields: &Map<String, Value>) -> Option<&'static str> {
    let options = fields.get("options").and_then(Value::as_array);
    let options = options.into_iter().flatten();
    let options = options.map(|option| option.get("value").unwrap_or(option));
    let mut values = fields.get("default").into_iter().chain(options);
    match values.next()? {
        Value::Bool(_) => Some("bool"),
        Value::Number(n) if n.is_f64() || values.any(Value::is_f64) => Some("float"),
        Value::Number(_) => Some("int"),
        Value::String(_) => Some("string"),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn parse(yaml: &str) -> serde_json::Result<Input> {
        Input::parse("a", yaml_serde::from_str(yaml).unwrap())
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
