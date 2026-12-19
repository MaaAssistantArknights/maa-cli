use std::{fmt::Display, str::FromStr};

use maa_question::{Confirm, Inquiry, Question, Resolve, Select};
use maa_value::primitive::MAAPrimitive;

use super::ResolveError;

/// A resolver that can answer every kind of input.
pub trait InputResolver:
    Resolve<Confirm>
    + Resolve<Inquiry<i32>>
    + Resolve<Inquiry<f32>>
    + Resolve<Inquiry<String>>
    + Resolve<Select<i32>>
    + Resolve<Select<f32>>
    + Resolve<Select<String>>
{
}

impl<R> InputResolver for R where
    R: Resolve<Confirm>
        + Resolve<Inquiry<i32>>
        + Resolve<Inquiry<f32>>
        + Resolve<Inquiry<String>>
        + Resolve<Select<i32>>
        + Resolve<Select<f32>>
        + Resolve<Select<String>>
{
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Input {
    Bool(Confirm),
    Int(Ask<i32>),
    Float(Ask<f32>),
    String(Ask<String>),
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

    pub(super) fn resolve(
        self,
        resolver: &mut impl InputResolver,
    ) -> Result<MAAPrimitive, ResolveError> {
        match self {
            Self::Bool(question) => answer(question, resolver).map(Into::into),
            Self::Int(ask) => ask.resolve(resolver).map(Into::into),
            Self::Float(ask) => ask.resolve(resolver).map(Into::into),
            Self::String(ask) => ask.resolve(resolver).map(Into::into),
        }
    }
}

impl<T: FromStr<Err: Display> + PartialEq> Ask<T> {
    fn id(&self) -> Option<&str> {
        match self {
            Self::Inquiry(question) => question.id(),
            Self::Select(question) => question.id(),
        }
    }

    fn resolve<R>(self, resolver: &mut R) -> Result<T, ResolveError>
    where
        R: Resolve<Inquiry<T>> + Resolve<Select<T>>,
    {
        match self {
            Self::Inquiry(question) => answer(question, resolver),
            Self::Select(question) => answer(question, resolver),
        }
    }
}

fn answer<Q: Question, R: Resolve<Q>>(
    question: Q,
    resolver: &mut R,
) -> Result<Q::Answer, ResolveError> {
    resolver
        .resolve(question)
        .map_err(|error| ResolveError::Input(Box::new(error)))
}
