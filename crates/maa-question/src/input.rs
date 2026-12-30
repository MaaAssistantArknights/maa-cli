use std::{fmt::Display, str::FromStr};

use crate::{Confirm, Error, Inquiry, Resolver, Select};

/// A question that can be answered interactively, by a preset or by its default.
pub trait Question {
    /// The value returned by the question.
    type Answer;

    /// Returns the ID used to look up a preset answer.
    fn id(&self) -> Option<&str>;

    /// Supplies a description when the question has none.
    fn set_default_description(&mut self, description: &str);

    /// Resolves the question using the configured answer sources.
    ///
    /// # Errors
    ///
    /// Returns an error if the preset is invalid, a batch default is missing or input fails.
    fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<Self::Answer, Error>;
}

/// Associates an answer type with the questions that can produce it.
pub trait Askable: Sized {
    /// The supported question or choice of questions.
    type Question: Question<Answer = Self>;
}

/// The question used to obtain a value of type `T`.
pub type Input<T> = <T as Askable>::Question;

impl Askable for bool {
    type Question = Confirm;
}

impl Askable for String {
    type Question = Ask<Self>;
}

impl Askable for i32 {
    type Question = Ask<Self>;
}

/// A free-form question or a selection from a list of options.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde(untagged))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Ask<T> {
    Inquiry(Inquiry<T>),
    Select(Select<T>),
}

impl<T: Clone + Display + FromStr<Err: Display> + PartialEq> Question for Ask<T> {
    type Answer = T;

    fn id(&self) -> Option<&str> {
        match self {
            Self::Inquiry(question) => question.id(),
            Self::Select(question) => question.id(),
        }
    }

    fn set_default_description(&mut self, description: &str) {
        match self {
            Self::Inquiry(question) => question.set_default_description(description),
            Self::Select(question) => question.set_default_description(description),
        }
    }

    fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<T, Error> {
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

    #[test]
    fn resolve_by_answer_type() -> Result<(), Error> {
        fn answer<T: Askable>(input: Input<T>) -> Result<T, Error> {
            input.resolve(&mut Resolver::batch())
        }

        assert!(answer::<bool>(Confirm::new().with_default(true))?);
        assert_eq!(
            answer::<i32>(Ask::Inquiry(Inquiry::new().with_default(3)))?,
            3
        );
        let options = Select::new(["a".to_owned(), "b".to_owned()])
            .unwrap()
            .with_default_index(2)
            .unwrap();
        assert_eq!(answer::<String>(Ask::Select(options))?, "b");
        Ok(())
    }
}
