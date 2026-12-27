use std::{fmt, marker::PhantomData, str::FromStr};

use maa_question::{Confirm, Error, Inquiry, Resolver, Select};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{DeserializeOwned, Error as _},
};
use serde_json::{Map, Number, Value};

use crate::{Kind, field::FieldType, template::input_fields};

/// A parameter type for which the CLI can ask a question.
pub trait InputSpec {
    /// The type of the parameter receiving the answer.
    const KIND: Kind;
}

macro_rules! input_types {
    ($($ty:ty),*) => {
        $(impl InputSpec for $ty {
            const KIND: Kind = <$ty as FieldType>::KIND;
        })*
    };
}

input_types!(bool, i64, Number, String);

/// The declaration of a question for `T`, or its partial override when `CHANGE` is true.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(transparent)]
pub struct InputFields<T: InputSpec, const CHANGE: bool> {
    fields: Map<String, Value>,
    #[serde(skip)]
    answer: PhantomData<T>,
}

impl<T: InputSpec, const CHANGE: bool> InputFields<T, CHANGE> {
    /// Returns the fields as written, without inferred defaults.
    pub fn fields(&self) -> &Map<String, Value> {
        &self.fields
    }
}

impl<'de, T: InputSpec, const CHANGE: bool> Deserialize<'de> for InputFields<T, CHANGE> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let fields = input_fields(Value::deserialize(deserializer)?).map_err(D::Error::custom)?;
        if CHANGE {
            // An override can change just one field. Check the whole question after merging it.
            for (key, value) in &fields {
                if !is_change(T::KIND, key, value) {
                    return Err(D::Error::custom(format!("invalid change to `{key}`")));
                }
            }
        } else {
            let input = Input::parse("", fields.clone()).map_err(D::Error::custom)?;
            if !T::KIND.answers().contains(&input.answer_type()) {
                return Err(D::Error::custom(format!("expected {}", T::KIND.describe())));
            }
        }
        Ok(Self {
            fields,
            answer: PhantomData,
        })
    }
}

fn is_change(kind: Kind, key: &str, value: &Value) -> bool {
    match key {
        "type" => InputType::deserialize(value).is_ok_and(|ty| kind.answers().contains(&ty)),
        "description" | "id" => value.is_string(),
        "default" => kind.accepts(value),
        "options" if kind != Kind::Bool => value.as_array().is_some_and(|options| {
            !options.is_empty()
                && options
                    .iter()
                    .all(|item| kind.accepts(item.get("value").unwrap_or(item)))
        }),
        "default_index" if kind != Kind::Bool => value.as_u64().is_some_and(|i| i > 0),
        "allow_custom" if kind != Kind::Bool => value.is_boolean(),
        _ => false,
    }
}

/// A parameter that is asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    /// The fields as written, with the type and the description filled in.
    fields: Map<String, Value>,
    question: Question,
}

/// The type of the answer to an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputType {
    Bool,
    Int,
    Float,
    String,
}

/// A question whose answer becomes the value of a parameter.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Question {
    Bool(Confirm),
    Int(Ask<i64>),
    Float(Ask<Number>),
    String(Ask<String>),
}

/// A question that offers a selection if it has `options`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "Map<String, Value>", bound = "T: DeserializeOwned")]
enum Ask<T> {
    Inquiry(Inquiry<T>),
    Select(Select<T>),
}

impl Input {
    /// Parses the input of a parameter, filling in its type and description if omitted.
    pub(crate) fn parse(name: &str, mut fields: Map<String, Value>) -> serde_json::Result<Self> {
        fields.entry("description").or_insert_with(|| name.into());
        if !fields.contains_key("type")
            && let Some(inferred) = infer_type(&fields)
        {
            fields.insert("type".to_owned(), inferred.into());
        }
        let question = serde_json::from_value(fields.clone().into())?;
        Ok(Self { fields, question })
    }

    /// Replaces some fields. The type stays the same unless it is among them.
    pub(crate) fn with_fields(&self, changes: &Map<String, Value>) -> Result<Self, String> {
        let mut fields = self.fields.clone();
        fields.extend(changes.clone());
        match serde_json::from_value(fields.clone().into()) {
            Ok(question) => Ok(Self { fields, question }),
            Err(error) => Err(format!(
                "cannot change the {} input like this: {error}",
                self.fields["type"]
            )),
        }
    }

    /// Returns the type of the answer.
    pub fn answer_type(&self) -> InputType {
        match &self.question {
            Question::Bool(_) => InputType::Bool,
            Question::Int(_) => InputType::Int,
            Question::Float(_) => InputType::Float,
            Question::String(_) => InputType::String,
        }
    }

    /// Returns the id by which presets answer the input.
    pub fn id(&self) -> Option<&str> {
        match &self.question {
            Question::Bool(question) => question.id(),
            Question::Int(ask) => ask.id(),
            Question::Float(ask) => ask.id(),
            Question::String(ask) => ask.id(),
        }
    }

    pub(crate) fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<Value, Error> {
        Ok(match &self.question {
            Question::Bool(question) => question.resolve(resolver)?.into(),
            Question::Int(ask) => ask.resolve(resolver)?.into(),
            Question::Float(ask) => ask.resolve(resolver)?.into(),
            Question::String(ask) => ask.resolve(resolver)?.into(),
        })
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
