use std::{fmt::Display, str::FromStr};

use maa_question::{Choice, Confirm, Inquiry, Select};
use maa_value::{map::StringMap, primitive::MAAPrimitive, value::MAAValue};

use super::{
    Field, ParamsTemplate, Template,
    input::{Ask, Input},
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

impl TryFrom<StringMap<MAAValue>> for ParamsTemplate {
    type Error = ParseError;

    fn try_from(params: StringMap<MAAValue>) -> Result<Self> {
        params
            .into_iter()
            .map(|(name, value)| Ok((name.clone(), parse_field(&name, value)?)))
            .collect::<Result<_>>()
            .map(Self)
    }
}

fn parse_field(path: &str, value: MAAValue) -> Result<Field> {
    let MAAValue::Object(map) = value else {
        return Ok(Field {
            condition: StringMap::new(),
            value: parse_template(path, value)?,
        });
    };
    if !map.contains_key("if") {
        return Ok(Field {
            condition: StringMap::new(),
            value: parse_template(path, MAAValue::Object(map))?,
        });
    }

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

fn parse_template(path: &str, value: MAAValue) -> Result<Template> {
    match value {
        MAAValue::Primitive(value) => Ok(Template::Primitive(value)),
        MAAValue::Array(items) => items
            .into_iter()
            .enumerate()
            .map(|(i, item)| parse_template(&format!("{path}[{i}]"), item))
            .collect::<Result<_>>()
            .map(Template::Array),
        MAAValue::Object(map) if map.contains_key("if") => {
            error(path, "`if` is only allowed on a named parameter")
        }
        MAAValue::Object(map) if map.contains_key("input") => {
            let mut keys = Keys::new(path, map);
            let input = keys.take_required("input")?;
            keys.finish()?;
            parse_input(path, input).map(Template::Input)
        }
        MAAValue::Object(map) => map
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
    fn of(value: &MAAPrimitive) -> Self {
        match value {
            MAAPrimitive::Bool(_) => Self::Bool,
            MAAPrimitive::Int(_) => Self::Int,
            MAAPrimitive::Float(_) => Self::Float,
            MAAPrimitive::String(_) => Self::String,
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
    value: MAAPrimitive,
    description: Option<String>,
}

struct RawInput {
    path: String,
    kind: Kind,
    id: Option<String>,
    description: String,
    default: Option<MAAPrimitive>,
    options: Option<Vec<RawOption>>,
    allow_custom: bool,
}

fn parse_input(name: &str, value: MAAValue) -> Result<Input> {
    let raw = RawInput::parse(name, value)?;
    match raw.kind {
        Kind::Bool => raw.confirm().map(Input::Bool),
        Kind::Int => raw.ask().map(Input::Int),
        Kind::Float => raw.ask().map(Input::Float),
        Kind::String => raw.ask().map(Input::String),
    }
}

impl RawInput {
    fn parse(name: &str, value: MAAValue) -> Result<Self> {
        let path = format!("{name}.input");
        let MAAValue::Object(map) = value else {
            return error(&path, "expected an object");
        };

        let mut keys = Keys::new(&path, map);
        let kind = keys.take_string("type")?;
        let id = keys.take_string("id")?;
        let description = keys.take_string("description")?;
        let default = keys.take_primitive("default")?;
        let options = keys.take_options()?;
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
        // A number typed at the prompt is the index of an option.
        if allow_custom && matches!(kind, Kind::Int | Kind::Float) {
            return error(&path, "`allow_custom` is not supported for numbers");
        }

        Ok(Self {
            kind,
            id,
            description: description.unwrap_or_else(|| name.to_owned()),
            default,
            options,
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
        let default = self.default.map(|value| convert(path, value)).transpose()?;

        let Some(options) = self.options else {
            let mut question = Inquiry::new().with_description(self.description);
            if let Some(id) = self.id {
                question = question.with_id(id);
            }
            if let Some(default) = default {
                question = question.with_default(default);
            }
            return Ok(Ask::Inquiry(question));
        };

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
        if let Some(default) = default {
            question = match question.with_default(default) {
                Some(question) => question,
                None => return error(path, "`default` is not one of the options"),
            };
        }
        Ok(Ask::Select(question))
    }
}

fn infer_kind<'a>(path: &str, values: impl Iterator<Item = &'a MAAPrimitive>) -> Result<Kind> {
    let mut inferred = None;
    for kind in values.map(Kind::of) {
        inferred = match (inferred, kind) {
            (None, kind) => Some(kind),
            (Some(previous), kind) if previous == kind => Some(kind),
            (Some(Kind::Int), Kind::Float) | (Some(Kind::Float), Kind::Int) => Some(Kind::Float),
            (Some(previous), kind) => {
                return error(
                    path,
                    format!(
                        "`default` and `options` mix {} and {}",
                        previous.name(),
                        kind.name()
                    ),
                );
            }
        };
    }
    match inferred {
        Some(kind) => Ok(kind),
        None => error(path, "`type` is required without `default` or `options`"),
    }
}

trait Scalar: FromStr<Err: Display> + PartialEq {
    const KIND: Kind;

    fn from_primitive(value: MAAPrimitive) -> Option<Self>;
}

macro_rules! impl_scalar {
    ($type:ty, $kind:ident, $($pattern:pat => $value:expr),+) => {
        impl Scalar for $type {
            const KIND: Kind = Kind::$kind;

            fn from_primitive(value: MAAPrimitive) -> Option<Self> {
                match value {
                    $($pattern => Some($value),)+
                    _ => None,
                }
            }
        }
    };
}

impl_scalar!(bool, Bool, MAAPrimitive::Bool(v) => v);
impl_scalar!(i32, Int, MAAPrimitive::Int(v) => v);
impl_scalar!(f32, Float, MAAPrimitive::Float(v) => v, MAAPrimitive::Int(v) => v as f32);
impl_scalar!(String, String, MAAPrimitive::String(v) => v);

fn convert<T: Scalar>(path: &str, value: MAAPrimitive) -> Result<T> {
    let actual = Kind::of(&value).name();
    match T::from_primitive(value) {
        Some(value) => Ok(value),
        None => error(
            path,
            format!("expected {} values, found {actual}", T::KIND.name()),
        ),
    }
}

/// The keys of an object, which must all be known.
struct Keys<'a> {
    path: &'a str,
    map: StringMap<MAAValue>,
}

impl<'a> Keys<'a> {
    fn new(path: &'a str, map: StringMap<MAAValue>) -> Self {
        Self { path, map }
    }

    fn take(&mut self, key: &str) -> Option<MAAValue> {
        self.map.swap_remove(key)
    }

    fn take_required(&mut self, key: &str) -> Result<MAAValue> {
        match self.take(key) {
            Some(value) => Ok(value),
            None => error(self.path, format!("missing field `{key}`")),
        }
    }

    fn take_primitive(&mut self, key: &str) -> Result<Option<MAAPrimitive>> {
        match self.take(key) {
            None => Ok(None),
            Some(MAAValue::Primitive(value)) => Ok(Some(value)),
            Some(_) => error(
                self.path,
                format!("`{key}` cannot be an array or an object"),
            ),
        }
    }

    fn take_string(&mut self, key: &str) -> Result<Option<String>> {
        match self.take(key) {
            None => Ok(None),
            Some(MAAValue::Primitive(MAAPrimitive::String(value))) => Ok(Some(value)),
            Some(_) => error(self.path, format!("`{key}` must be a string")),
        }
    }

    fn take_bool(&mut self, key: &str) -> Result<Option<bool>> {
        match self.take(key) {
            None => Ok(None),
            Some(MAAValue::Primitive(MAAPrimitive::Bool(value))) => Ok(Some(value)),
            Some(_) => error(self.path, format!("`{key}` must be a bool")),
        }
    }

    fn take_condition(&mut self) -> Result<StringMap<MAAPrimitive>> {
        let MAAValue::Object(map) = self.take_required("if")? else {
            return error(self.path, "`if` must map parameters to expected values");
        };
        if map.is_empty() {
            return error(self.path, "`if` cannot be empty");
        }
        map.into_iter()
            .map(|(name, value)| match value {
                MAAValue::Primitive(value) => Ok((name, value)),
                _ => error(
                    self.path,
                    format!("`if` cannot compare `{name}` with an array or an object"),
                ),
            })
            .collect()
    }

    fn take_options(&mut self) -> Result<Option<Vec<RawOption>>> {
        let items = match self.take("options") {
            None => return Ok(None),
            Some(MAAValue::Array(items)) => items,
            Some(_) => return error(self.path, "`options` must be an array"),
        };
        items
            .into_iter()
            .enumerate()
            .map(|(i, item)| {
                let path = format!("{}.options[{i}]", self.path);
                match item {
                    MAAValue::Primitive(value) => Ok(RawOption {
                        value,
                        description: None,
                    }),
                    MAAValue::Object(map) => {
                        let mut keys = Keys::new(&path, map);
                        let Some(value) = keys.take_primitive("value")? else {
                            return error(&path, "missing field `value`");
                        };
                        let description = keys.take_string("description")?;
                        keys.finish()?;
                        Ok(RawOption { value, description })
                    }
                    MAAValue::Array(_) => error(&path, "an option cannot be an array"),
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
        let params: StringMap<MAAValue> = yaml_serde::from_str(yaml).unwrap();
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
            (
                "{ default: 1, desciption: x }",
                "unknown field `desciption`",
            ),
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
            (
                "{ default: 1, options: [x] }",
                "`default` and `options` mix int and string",
            ),
            (
                "{ default: CE-7, options: [CE-5, CE-6] }",
                "`default` is not one of the options",
            ),
            ("{ type: int, options: [] }", "`options` cannot be empty"),
            ("{ options: [true] }", "`options` is not supported for bool"),
            (
                "{ type: string, allow_custom: true }",
                "`allow_custom` requires `options`",
            ),
            (
                "{ options: [1], allow_custom: true }",
                "`allow_custom` is not supported for numbers",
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
    fn deserialize_reports_the_path() {
        let error = yaml_serde::from_str::<ParamsTemplate>("a: { input: {} }").unwrap_err();
        assert!(error.to_string().contains("`a.input`"), "{error}");
    }
}
