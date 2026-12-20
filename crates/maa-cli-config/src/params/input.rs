use maa_question::{Confirm, Inquiry, Question, Resolver, Select};
use maa_value::primitive::MAAPrimitive;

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

    pub(super) fn resolve<R: Resolver>(self, resolver: &mut R) -> Result<MAAPrimitive, R::Error> {
        Ok(match self {
            Self::Bool(question) => resolver.resolve(question)?.into(),
            Self::Int(ask) => ask.resolve(resolver)?.into(),
            Self::Float(ask) => ask.resolve(resolver)?.into(),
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
