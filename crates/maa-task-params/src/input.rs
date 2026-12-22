use std::{fmt, str::FromStr};

use maa_question::{Confirm, Error, Inquiry, Resolver, Select};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Map, Number, Value};

/// A question whose answer becomes the value of a parameter.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(crate) enum Input {
    Bool(Confirm),
    Int(Ask<i64>),
    Float(Ask<Number>),
    String(Ask<String>),
}

/// A question that offers a selection if it has `options`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "Map<String, Value>", bound = "T: DeserializeOwned")]
pub(crate) enum Ask<T> {
    Inquiry(Inquiry<T>),
    Select(Select<T>),
}

impl Input {
    /// Parses the `input` of a parameter, filling in its type and description if omitted.
    pub(crate) fn parse(name: &str, mut input: Map<String, Value>) -> serde_json::Result<Self> {
        input.entry("description").or_insert_with(|| name.into());
        if !input.contains_key("type")
            && let Some(inferred) = infer_type(&input)
        {
            input.insert("type".to_owned(), inferred.into());
        }
        serde_json::from_value(input.into())
    }

    pub(crate) fn id(&self) -> Option<&str> {
        match self {
            Self::Bool(question) => question.id(),
            Self::Int(ask) => ask.id(),
            Self::Float(ask) => ask.id(),
            Self::String(ask) => ask.id(),
        }
    }

    pub(crate) fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<Value, Error> {
        Ok(match self {
            Self::Bool(question) => question.resolve(resolver)?.into(),
            Self::Int(ask) => ask.resolve(resolver)?.into(),
            Self::Float(ask) => ask.resolve(resolver)?.into(),
            Self::String(ask) => ask.resolve(resolver)?.into(),
        })
    }
}

/// Infers the type from the default or the options. Numbers are floats if any of them is one.
fn infer_type(input: &Map<String, Value>) -> Option<&'static str> {
    let options = input.get("options").and_then(Value::as_array);
    let options = options.into_iter().flatten();
    let options = options.map(|option| option.get("value").unwrap_or(option));
    let mut values = input.get("default").into_iter().chain(options);
    match values.next()? {
        Value::Bool(_) => Some("bool"),
        Value::Number(n) if n.is_f64() || values.any(Value::is_f64) => Some("float"),
        Value::Number(_) => Some("int"),
        Value::String(_) => Some("string"),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

// `serde(untagged)` would hide which field is wrong.
impl<T: DeserializeOwned> TryFrom<Map<String, Value>> for Ask<T> {
    type Error = serde_json::Error;

    fn try_from(input: Map<String, Value>) -> serde_json::Result<Self> {
        if input.contains_key("options") {
            serde_json::from_value(input.into()).map(Self::Select)
        } else {
            serde_json::from_value(input.into()).map(Self::Inquiry)
        }
    }
}

impl<T> Ask<T> {
    fn id(&self) -> Option<&str> {
        match self {
            Self::Inquiry(question) => question.id(),
            Self::Select(question) => question.id(),
        }
    }

    fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<T, Error>
    where
        T: Clone + fmt::Display + FromStr<Err: fmt::Display> + PartialEq,
    {
        match self {
            Self::Inquiry(question) => question.resolve(resolver),
            Self::Select(question) => question.resolve(resolver),
        }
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
            ("{ default: true }", "bool"),
            ("{ default: 1 }", "int"),
            ("{ default: 0.5 }", "float"),
            ("{ default: x }", "string"),
            ("{ options: [1, 2] }", "int"),
            ("{ options: [1, 0.5] }", "float"),
            ("{ options: [{ value: CE-5 }, CE-6] }", "string"),
            ("{ type: float, default: 1 }", "float"),
            ("{ type: string }", "string"),
        ] {
            let actual = match parse(input).unwrap() {
                Input::Bool(_) => "bool",
                Input::Int(_) => "int",
                Input::Float(_) => "float",
                Input::String(_) => "string",
            };
            assert_eq!(actual, expected, "{input}");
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
