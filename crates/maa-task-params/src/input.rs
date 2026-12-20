use std::{fmt, str::FromStr};

use maa_question::{Confirm, Inquiry, Question, Resolver, Select};
use serde_json::{Number, Value};

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Input {
    Bool(Confirm),
    Int(Ask<Integer>),
    Float(Ask<FiniteFloat>),
    String(Ask<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Integer(pub(super) Number);

impl FromStr for Integer {
    type Err = &'static str;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        input
            .parse::<i128>()
            .ok()
            .and_then(Number::from_i128)
            .map(Self)
            .ok_or("expected a JSON integer")
    }
}

impl fmt::Display for Integer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FiniteFloat(f64);

impl FiniteFloat {
    pub(super) fn from_number(number: &Number) -> Result<Self, &'static str> {
        let value = number.as_f64().ok_or("expected a finite float")?;
        if number.is_f64() || number.as_i128() == Some(value as i128) {
            Ok(Self(value))
        } else {
            Err("integer cannot be represented exactly as a float")
        }
    }
}

impl FromStr for FiniteFloat {
    type Err = &'static str;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        if let Ok(Integer(number)) = input.parse() {
            return Self::from_number(&number);
        }
        let value: f64 = input.parse().map_err(|_| "expected a float")?;
        if value.is_finite() {
            Ok(Self(value))
        } else {
            Err("expected a finite float")
        }
    }
}

impl fmt::Display for FiniteFloat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Ask<T> {
    Inquiry(Inquiry<T>),
    Select(Select<T>),
}

impl Input {
    pub(super) fn id(&self) -> Option<&str> {
        match self {
            Self::Bool(question) => question.id(),
            Self::Int(ask) => ask.id(),
            Self::Float(ask) => ask.id(),
            Self::String(ask) => ask.id(),
        }
    }

    pub(super) fn resolve<R: Resolver>(self, resolver: &mut R) -> Result<Value, R::Error> {
        Ok(match self {
            Self::Bool(question) => resolver.resolve(question)?.into(),
            Self::Int(ask) => Value::Number(ask.resolve(resolver)?.0),
            Self::Float(ask) => ask.resolve(resolver)?.0.into(),
            Self::String(ask) => ask.resolve(resolver)?.into(),
        })
    }
}

impl<T> Ask<T>
where
    Inquiry<T>: Question<Answer = T>,
    Select<T>: Question<Answer = T>,
{
    fn id(&self) -> Option<&str> {
        match self {
            Self::Inquiry(question) => question.id(),
            Self::Select(question) => question.id(),
        }
    }

    fn resolve<R: Resolver>(self, resolver: &mut R) -> Result<T, R::Error> {
        match self {
            Self::Inquiry(question) => resolver.resolve(question),
            Self::Select(question) => resolver.resolve(question),
        }
    }
}
