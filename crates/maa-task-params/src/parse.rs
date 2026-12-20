use maa_question::{Choice, Confirm, Inquiry, Select};
use serde_json::{Map, Value};

use super::{
    Field, ParamsTemplate, Template,
    input::{Ask, FiniteFloat, Input, Integer},
};

/// A parameter that does not follow the format.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("`{path}`: {message}")]
pub struct ParseError {
    path: String,
    message: String,
}

type Result<T, E = ParseError> = std::result::Result<T, E>;

fn error<T>(path: &str, message: impl Into<String>) -> Result<T> {
    Err(ParseError {
        path: path.to_owned(),
        message: message.into(),
    })
}

impl TryFrom<Value> for ParamsTemplate {
    type Error = ParseError;

    fn try_from(value: Value) -> Result<Self> {
        match value {
            Value::Object(map) => Self::try_from(map),
            _ => error("params", "expected an object"),
        }
    }
}

impl TryFrom<Map<String, Value>> for ParamsTemplate {
    type Error = ParseError;

    fn try_from(params: Map<String, Value>) -> Result<Self> {
        params
            .into_iter()
            .map(|(name, value)| {
                let field = parse_field(&name, value)?;
                Ok((name, field))
            })
            .collect::<Result<_>>()
            .map(Self)
    }
}

fn parse_field(path: &str, value: Value) -> Result<Field> {
    let map = match value {
        Value::Object(map) if map.contains_key("if") => map,
        value => {
            return Ok(Field {
                condition: Map::new(),
                value: parse_template(path, value)?,
            });
        }
    };

    let mut keys = Keys::new(path, map);
    let condition = keys.take_condition()?;
    let value = match (keys.take("input"), keys.take("value")) {
        (Some(input), None) => Template::Input(parse_input(path, input)?),
        (None, Some(value)) => parse_template(path, value)?,
        _ => return error(path, "`if` requires either `input` or `value`"),
    };
    keys.finish()?;
    Ok(Field { condition, value })
}

// Deserializing non-finite YAML or TOML numbers into a JSON value also produces null.
const INVALID_NULL: &str = "null and non-finite numbers are not supported";

fn parse_template(path: &str, value: Value) -> Result<Template> {
    match value {
        Value::Null => error(path, INVALID_NULL),
        Value::Bool(_) | Value::Number(_) | Value::String(_) => Ok(Template::Primitive(value)),
        Value::Array(items) => items
            .into_iter()
            .enumerate()
            .map(|(i, item)| parse_template(&format!("{path}[{i}]"), item))
            .collect::<Result<_>>()
            .map(Template::Array),
        Value::Object(map) if map.contains_key("if") => {
            error(path, "`if` is only allowed on a named parameter")
        }
        Value::Object(map) if map.contains_key("input") => {
            let mut keys = Keys::new(path, map);
            let input = keys.take_required("input")?;
            keys.finish()?;
            parse_input(path, input).map(Template::Input)
        }
        Value::Object(map) => map
            .into_iter()
            .map(|(name, value)| {
                let field = parse_field(&format!("{path}.{name}"), value)?;
                Ok((name, field))
            })
            .collect::<Result<_>>()
            .map(Template::Object),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bool,
    Int,
    Float,
    String,
}

impl Kind {
    fn of(value: &Value) -> Result<Self, &'static str> {
        match value {
            Value::Bool(_) => Ok(Self::Bool),
            Value::Number(n) if n.is_f64() => Ok(Self::Float),
            Value::Number(_) => Ok(Self::Int),
            Value::String(_) => Ok(Self::String),
            Value::Null => Err(INVALID_NULL),
            Value::Array(_) | Value::Object(_) => Err("expected a scalar value"),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Int => "int",
            Self::Float => "float",
            Self::String => "string",
        }
    }
}

struct RawOption {
    value: Value,
    description: Option<String>,
}

struct RawInput {
    path: String,
    kind: Kind,
    id: Option<String>,
    description: String,
    default: Option<Value>,
    options: Option<Vec<RawOption>>,
    default_index: Option<usize>,
    allow_custom: bool,
}

fn parse_input(name: &str, value: Value) -> Result<Input> {
    let raw = RawInput::parse(name, value)?;
    match raw.kind {
        Kind::Bool => raw.confirm().map(Input::Bool),
        Kind::Int => raw.ask().map(Input::Int),
        Kind::Float => raw.ask().map(Input::Float),
        Kind::String => raw.ask().map(Input::String),
    }
}

impl RawInput {
    fn parse(name: &str, value: Value) -> Result<Self> {
        let path = format!("{name}.input");
        let Value::Object(map) = value else {
            return error(&path, "expected an object");
        };

        let mut keys = Keys::new(&path, map);
        let kind = keys.take_string("type")?;
        let id = keys.take_string("id")?;
        let description = keys.take_string("description")?;
        let default = keys.take_primitive("default")?;
        let options = keys.take_options()?;
        if options.is_some() && default.is_some() {
            return error(
                &path,
                "use `default_index` instead of `default` with `options`",
            );
        }
        let default_index = match keys.take("default_index") {
            None => None,
            Some(_) if options.is_none() => {
                return error(&path, "`default_index` requires `options`");
            }
            Some(value) => {
                let Some(index) = value.as_u64().and_then(|n| usize::try_from(n).ok()) else {
                    return error(&path, "`default_index` must be a positive integer");
                };
                Some(index)
            }
        };
        let allow_custom = keys.take_bool("allow_custom")?.unwrap_or(false);
        keys.finish()?;

        let kind = match kind.as_deref() {
            Some("bool") => Kind::Bool,
            Some("int") => Kind::Int,
            Some("float") => Kind::Float,
            Some("string") => Kind::String,
            Some(other) => {
                return error(
                    &path,
                    format!("unknown type `{other}`, expected bool, int, float or string"),
                );
            }
            None => infer_kind(
                &path,
                default
                    .iter()
                    .chain(options.iter().flatten().map(|option| &option.value)),
            )?,
        };

        if allow_custom && options.is_none() {
            return error(&path, "`allow_custom` requires `options`");
        }

        Ok(Self {
            kind,
            id,
            description: description.unwrap_or_else(|| name.to_owned()),
            default,
            options,
            default_index,
            allow_custom,
            path,
        })
    }

    fn confirm(self) -> Result<Confirm> {
        if self.options.is_some() {
            return error(&self.path, "`options` is not supported for bool");
        }
        let mut question = Confirm::new().with_description(self.description);
        if let Some(id) = self.id {
            question = question.with_id(id);
        }
        if let Some(default) = self.default {
            question = question.with_default(convert(&self.path, default)?);
        }
        Ok(question)
    }

    fn ask<T: Scalar>(self) -> Result<Ask<T>> {
        let path = &self.path;
        let Some(options) = self.options else {
            let mut question = Inquiry::new().with_description(self.description);
            if let Some(id) = self.id {
                question = question.with_id(id);
            }
            if let Some(default) = self.default {
                question = question.with_default(convert(path, default)?);
            }
            return Ok(Ask::Inquiry(question));
        };

        let count = options.len();
        let choices = options
            .into_iter()
            .map(|RawOption { value, description }| {
                let choice = Choice::new(convert::<T>(path, value)?);
                Ok(match description {
                    Some(description) => choice.with_description(description),
                    None => choice,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let Some(mut question) = Select::new(choices) else {
            return error(path, "`options` cannot be empty");
        };
        question = question.with_description(self.description);
        if let Some(id) = self.id {
            question = question.with_id(id);
        }
        if self.allow_custom {
            question = question.allow_custom();
        }
        if let Some(index) = self.default_index {
            let Some(selected) = question.with_default_index(index) else {
                return error(
                    path,
                    format!("`default_index` must be between 1 and {count}"),
                );
            };
            question = selected;
        }
        Ok(Ask::Select(question))
    }
}

fn infer_kind<'a>(path: &str, values: impl Iterator<Item = &'a Value>) -> Result<Kind> {
    let mut inferred = None;
    for value in values {
        let kind = Kind::of(value).or_else(|message| error(path, message))?;
        inferred = match (inferred, kind) {
            (None, kind) => Some(kind),
            (Some(previous), kind) if previous == kind => Some(kind),
            (Some(Kind::Int), Kind::Float) | (Some(Kind::Float), Kind::Int) => Some(Kind::Float),
            (Some(previous), kind) => {
                return error(
                    path,
                    format!("`options` mix {} and {}", previous.name(), kind.name()),
                );
            }
        };
    }
    match inferred {
        Some(kind) => Ok(kind),
        None => error(path, "`type` is required without `default` or `options`"),
    }
}

trait Scalar: Sized {
    fn from_primitive(value: Value) -> Result<Self, String>;
}

macro_rules! impl_scalar {
    ($type:ty, $kind:ident, $pattern:pat $(if $guard:expr)? => $value:expr) => {
        impl Scalar for $type {
            fn from_primitive(value: Value) -> Result<Self, String> {
                match value {
                    $pattern $(if $guard)? => Ok($value),
                    other => {
                        let expected = Kind::$kind.name();
                        let actual = Kind::of(&other)?.name();
                        Err(format!("expected {expected} values, found {actual}"))
                    }
                }
            }
        }
    };
}

impl_scalar!(bool, Bool, Value::Bool(v) => v);
impl_scalar!(Integer, Int, Value::Number(v) if !v.is_f64() => Integer(v));
impl_scalar!(FiniteFloat, Float, Value::Number(v) => FiniteFloat::from_number(&v)?);
impl_scalar!(String, String, Value::String(v) => v);

fn convert<T: Scalar>(path: &str, value: Value) -> Result<T> {
    T::from_primitive(value).or_else(|message| error(path, message))
}

/// The keys of an object, which must all be known.
struct Keys<'a> {
    path: &'a str,
    map: Map<String, Value>,
}

impl<'a> Keys<'a> {
    fn new(path: &'a str, map: Map<String, Value>) -> Self {
        Self { path, map }
    }

    fn take(&mut self, key: &str) -> Option<Value> {
        self.map.swap_remove(key)
    }

    fn take_required(&mut self, key: &str) -> Result<Value> {
        match self.take(key) {
            Some(value) => Ok(value),
            None => error(self.path, format!("missing field `{key}`")),
        }
    }

    fn take_primitive(&mut self, key: &str) -> Result<Option<Value>> {
        match self.take(key) {
            None => Ok(None),
            Some(Value::Null) => error(self.path, INVALID_NULL),
            Some(value @ (Value::Bool(_) | Value::Number(_) | Value::String(_))) => Ok(Some(value)),
            Some(_) => error(
                self.path,
                format!("`{key}` cannot be an array or an object"),
            ),
        }
    }

    fn take_string(&mut self, key: &str) -> Result<Option<String>> {
        match self.take(key) {
            None => Ok(None),
            Some(Value::String(value)) => Ok(Some(value)),
            Some(_) => error(self.path, format!("`{key}` must be a string")),
        }
    }

    fn take_bool(&mut self, key: &str) -> Result<Option<bool>> {
        match self.take(key) {
            None => Ok(None),
            Some(Value::Bool(value)) => Ok(Some(value)),
            Some(_) => error(self.path, format!("`{key}` must be a bool")),
        }
    }

    fn take_condition(&mut self) -> Result<Map<String, Value>> {
        let Value::Object(map) = self.take_required("if")? else {
            return error(self.path, "`if` must map parameters to expected values");
        };
        if map.is_empty() {
            return error(self.path, "`if` cannot be empty");
        }
        for (name, value) in &map {
            match value {
                Value::Null => return error(&format!("{}.if.{name}", self.path), INVALID_NULL),
                Value::Array(_) | Value::Object(_) => {
                    return error(
                        self.path,
                        format!("`if` cannot compare `{name}` with an array or an object"),
                    );
                }
                _ => {}
            }
        }
        Ok(map)
    }

    fn take_options(&mut self) -> Result<Option<Vec<RawOption>>> {
        let items = match self.take("options") {
            None => return Ok(None),
            Some(Value::Array(items)) => items,
            Some(_) => return error(self.path, "`options` must be an array"),
        };
        items
            .into_iter()
            .enumerate()
            .map(|(i, item)| {
                let path = format!("{}.options[{i}]", self.path);
                match item {
                    Value::Null => error(&path, INVALID_NULL),
                    value @ (Value::Bool(_) | Value::Number(_) | Value::String(_)) => {
                        Ok(RawOption {
                            value,
                            description: None,
                        })
                    }
                    Value::Object(map) => {
                        let mut keys = Keys::new(&path, map);
                        let Some(value) = keys.take_primitive("value")? else {
                            return error(&path, "missing field `value`");
                        };
                        let description = keys.take_string("description")?;
                        keys.finish()?;
                        Ok(RawOption { value, description })
                    }
                    Value::Array(_) => error(&path, "an option cannot be an array"),
                }
            })
            .collect::<Result<_>>()
            .map(Some)
    }

    fn finish(self) -> Result<()> {
        match self.map.keys().next() {
            Some(key) => error(self.path, format!("unknown field `{key}`")),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn parse(yaml: &str) -> Result<Template> {
        let params: Map<String, Value> = yaml_serde::from_str(yaml).unwrap();
        let mut params = ParamsTemplate::try_from(params)?;
        Ok(params.0.swap_remove("a").unwrap().value)
    }

    #[track_caller]
    fn assert_error(yaml: &str, expected: &str) {
        assert_eq!(parse(yaml).unwrap_err().to_string(), expected);
    }

    #[test]
    fn type_is_inferred() {
        for (input, expected) in [
            ("{ default: true }", Kind::Bool),
            ("{ default: 1 }", Kind::Int),
            ("{ default: 0.5 }", Kind::Float),
            ("{ default: x }", Kind::String),
            ("{ options: [1, 2] }", Kind::Int),
            ("{ options: [1, 0.5] }", Kind::Float),
            ("{ options: [CE-5, CE-6], default_index: 2 }", Kind::String),
            ("{ type: float, default: 1 }", Kind::Float),
            ("{ type: string }", Kind::String),
        ] {
            let Template::Input(input) = parse(&format!("a: {{ input: {input} }}")).unwrap() else {
                panic!("{input} is not an input");
            };
            let actual = match input {
                Input::Bool(_) => Kind::Bool,
                Input::Int(_) => Kind::Int,
                Input::Float(_) => Kind::Float,
                Input::String(_) => Kind::String,
            };
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn invalid_inputs() {
        for (input, expected) in [
            ("3", "expected an object"),
            ("{ default: 1, label: x }", "unknown field `label`"),
            (
                "{ description: x }",
                "`type` is required without `default` or `options`",
            ),
            (
                "{ type: number }",
                "unknown type `number`, expected bool, int, float or string",
            ),
            (
                "{ type: int, default: x }",
                "expected int values, found string",
            ),
            ("{ options: [1, x] }", "`options` mix int and string"),
            ("{ type: int, options: [] }", "`options` cannot be empty"),
            (
                "{ type: float, default: 9007199254740993 }",
                "integer cannot be represented exactly as a float",
            ),
            (
                "{ options: [0.5, 9007199254740993] }",
                "integer cannot be represented exactly as a float",
            ),
            ("{ options: [true] }", "`options` is not supported for bool"),
            (
                "{ type: string, allow_custom: true }",
                "`allow_custom` requires `options`",
            ),
            (
                "{ type: int, options: [1, 0.5], allow_custom: true }",
                "expected int values, found float",
            ),
            (
                "{ default: [1] }",
                "`default` cannot be an array or an object",
            ),
            ("{ default: 1, id: 1 }", "`id` must be a string"),
        ] {
            assert_error(
                &format!("a: {{ input: {input} }}"),
                &format!("`a.input`: {expected}"),
            );
        }
    }

    #[test]
    fn select_defaults_must_refer_to_listed_options() {
        for input in [
            "options: [1, 2], default: 2",
            "options: [1, 2], default: 3, allow_custom: true",
            "options: [1, 2], default: 1, default_index: 1",
        ] {
            assert_error(
                &format!("a: {{ input: {{ {input} }} }}"),
                "`a.input`: use `default_index` instead of `default` with `options`",
            );
        }
        assert_error(
            "a: { input: { type: bool, default_index: 1 } }",
            "`a.input`: `default_index` requires `options`",
        );
        for index in ["-1", "1.0", "'1'", "true", "null"] {
            assert_error(
                &format!("a: {{ input: {{ options: [10, 20], default_index: {index} }} }}"),
                "`a.input`: `default_index` must be a positive integer",
            );
        }
        for index in [0, 3] {
            assert_error(
                &format!(
                    "a: {{ input: {{ options: [10, 20], default_index: {index}, allow_custom: true }} }}"
                ),
                "`a.input`: `default_index` must be between 1 and 2",
            );
        }
    }

    #[test]
    fn invalid_fields() {
        for (yaml, expected) in [
            (
                "a: { input: { default: 1 }, default: 1 }",
                "`a`: unknown field `default`",
            ),
            (
                "a: { if: { b: 1 } }",
                "`a`: `if` requires either `input` or `value`",
            ),
            (
                "a: { if: { b: 1 }, input: { default: 1 }, value: 1 }",
                "`a`: `if` requires either `input` or `value`",
            ),
            ("a: { if: {}, value: 1 }", "`a`: `if` cannot be empty"),
            (
                "a: { if: { b: [1] }, value: 1 }",
                "`a`: `if` cannot compare `b` with an array or an object",
            ),
            (
                "a: [{ if: { b: 1 }, value: 1 }]",
                "`a[0]`: `if` is only allowed on a named parameter",
            ),
            (
                "a: { b: [{ input: { options: [{ desc: x }] } }] }",
                "`a.b[0].input.options[0]`: missing field `value`",
            ),
        ] {
            assert_error(yaml, expected);
        }
    }

    #[test]
    fn null_and_non_finite_parameters_are_rejected() {
        assert!(serde_json::from_str::<ParamsTemplate>("null").is_err());
        for (yaml, path) in [
            ("a: null", "a"),
            ("a: { input: { default: null } }", "a.input"),
            ("a: [{ b: .nan }]", "a[0].b"),
            ("a: { if: { b: -.inf }, value: 1 }", "a.if.b"),
            ("a: { input: { default: .inf } }", "a.input"),
            (
                "a: { input: { options: [0.5, .nan] } }",
                "a.input.options[1]",
            ),
            (
                "a: { input: { options: [{ value: -.inf }] } }",
                "a.input.options[0]",
            ),
        ] {
            assert_error(
                yaml,
                &format!("`{path}`: null and non-finite numbers are not supported"),
            );
        }
        assert!(serde_json::from_str::<ParamsTemplate>(r#"{"a":1e999}"#).is_err());
        assert!(toml::from_str::<ParamsTemplate>("a.input.default = nan").is_err());
    }

    #[test]
    fn deserialize_reports_the_path() {
        let error = yaml_serde::from_str::<ParamsTemplate>("a: { input: {} }").unwrap_err();
        assert!(error.to_string().contains("`a.input`"), "{error}");
    }
}
