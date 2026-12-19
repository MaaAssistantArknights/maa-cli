use std::{
    collections::HashMap,
    io::{self, BufRead, StdinLock, StdoutLock, Write},
};

use crate::Question;

/// A source of answers for questions of type `Q`.
pub trait Resolve<Q: Question> {
    type Error: std::error::Error + Send + Sync + 'static;

    fn resolve(&mut self, question: Q) -> Result<Q::Answer, Self::Error>;
}

/// A question without a default answer was asked in batch mode.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("No default answer for {0}")]
pub struct NoDefault(String);

/// Answers every question with its default.
#[derive(Debug, Clone, Copy, Default)]
pub struct BatchResolver;

impl<Q: Question> Resolve<Q> for BatchResolver {
    type Error = NoDefault;

    fn resolve(&mut self, question: Q) -> Result<Q::Answer, NoDefault> {
        question.default_answer().map_err(|question| {
            NoDefault(match (question.id(), question.description()) {
                (Some(id), _) => format!("question `{id}`"),
                (None, Some(description)) => format!("question `{description}`"),
                (None, None) => "an unnamed question".to_owned(),
            })
        })
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PresetError<E: std::error::Error + 'static> {
    #[error("Invalid answer for question `{id}`: {message}")]
    InvalidAnswer { id: String, message: String },
    #[error(transparent)]
    Fallback(E),
}

/// Answers questions by id and forwards the others to `fallback`.
#[derive(Debug, Clone)]
pub struct PresetResolver<R> {
    answers: HashMap<String, String>,
    fallback: R,
}

impl<R> PresetResolver<R> {
    pub fn new(answers: HashMap<String, String>, fallback: R) -> Self {
        Self { answers, fallback }
    }
}

impl<Q: Question, R: Resolve<Q>> Resolve<Q> for PresetResolver<R> {
    type Error = PresetError<R::Error>;

    fn resolve(&mut self, question: Q) -> Result<Q::Answer, Self::Error> {
        let Some((id, answer)) = question.id().and_then(|id| self.answers.get_key_value(id)) else {
            return self
                .fallback
                .resolve(question)
                .map_err(PresetError::Fallback);
        };
        question
            .interpret_value(answer)
            .map_err(|(_, message)| PresetError::InvalidAnswer {
                id: id.clone(),
                message,
            })
    }
}

/// How [`IoResolver`] should proceed after reading a prompt.
#[derive(Debug, PartialEq)]
pub enum PromptAction<Q: Question> {
    Answer(Q::Answer),
    /// Show the error and repeat the prompt.
    Retry(Q, String),
    /// Read a literal answer, bypassing menu shortcuts even on retries.
    Custom(Q),
}

impl<Q: Question> From<Result<Q::Answer, (Q, String)>> for PromptAction<Q> {
    fn from(result: Result<Q::Answer, (Q, String)>) -> Self {
        match result {
            Ok(answer) => Self::Answer(answer),
            Err((question, message)) => Self::Retry(question, message),
        }
    }
}

/// A question that can be asked by [`IoResolver`].
pub trait Prompt: Question {
    /// Writes text shown once before the first prompt.
    #[expect(unused_variables, reason = "No preamble by default")]
    fn write_preamble(&self, writer: &mut dyn Write) -> io::Result<()> {
        Ok(())
    }

    /// Writes the prompt, which is repeated until the question is answered.
    fn write_prompt(&self, writer: &mut dyn Write) -> io::Result<()>;

    /// Interprets a non-empty line, including any terminal shortcuts.
    fn interpret(self, input: &str) -> PromptAction<Self> {
        self.interpret_value(input).into()
    }
}

/// Asks questions on a reader and a writer.
///
/// Empty input selects the default answer. Questions without one are asked again. Reaching the end
/// of input is an [`UnexpectedEof`](io::ErrorKind::UnexpectedEof) error, even if there is a
/// default.
#[derive(Debug)]
pub struct IoResolver<R, W> {
    reader: R,
    writer: W,
}

impl<R: BufRead, W: Write> IoResolver<R, W> {
    pub fn new(reader: R, writer: W) -> Self {
        Self { reader, writer }
    }
}

impl IoResolver<StdinLock<'static>, StdoutLock<'static>> {
    /// Asks on the standard streams, which stay locked while the resolver is alive.
    pub fn stdio() -> Self {
        Self::new(io::stdin().lock(), io::stdout().lock())
    }
}

impl<Q: Prompt, R: BufRead, W: Write> Resolve<Q> for IoResolver<R, W> {
    type Error = io::Error;

    fn resolve(&mut self, mut question: Q) -> io::Result<Q::Answer> {
        question.write_preamble(&mut self.writer)?;
        let mut line = String::new();
        let mut custom = false;
        loop {
            if custom {
                write!(self.writer, "Please input a custom value")?;
            } else {
                question.write_prompt(&mut self.writer)?;
            }
            write!(self.writer, ": ")?;
            self.writer.flush()?;

            line.clear();
            if self.reader.read_line(&mut line)? == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "input ended before the question was answered",
                ));
            }

            let input = line.trim();
            let result = if input.is_empty() {
                question
                    .default_answer()
                    .map_err(|question| (question, "An answer is required".to_owned()))
                    .into()
            } else if custom {
                question.interpret_value(input).into()
            } else {
                question.interpret(input)
            };
            match result {
                PromptAction::Answer(answer) => return Ok(answer),
                PromptAction::Custom(returned) => {
                    question = returned;
                    custom = true;
                }
                PromptAction::Retry(returned, message) => {
                    writeln!(self.writer, "{message}")?;
                    question = returned;
                }
            }
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::{Choice, Confirm, Inquiry, Select};

    fn ask<Q: Prompt>(question: Q, input: &str) -> (io::Result<Q::Answer>, String) {
        let mut resolver = IoResolver::new(input.as_bytes(), Vec::new());
        let answer = resolver.resolve(question);
        (answer, String::from_utf8(resolver.writer).unwrap())
    }

    fn stages() -> Select<String> {
        Select::new([
            Choice::new("CE-5".to_owned()),
            Choice::new("CE-6".to_owned()).with_description("LMB"),
        ])
        .unwrap()
    }

    fn preset(id: &str, answer: &str) -> PresetResolver<BatchResolver> {
        PresetResolver::new([(id.to_owned(), answer.to_owned())].into(), BatchResolver)
    }

    #[test]
    fn batch_requires_default() {
        assert_eq!(
            BatchResolver.resolve(Confirm::new().with_default(true)),
            Ok(true)
        );
        for (question, expected) in [
            (
                Confirm::new().with_id("a").with_description("b"),
                "No default answer for question `a`",
            ),
            (
                Confirm::new().with_description("b"),
                "No default answer for question `b`",
            ),
            (Confirm::new(), "No default answer for an unnamed question"),
        ] {
            let error = BatchResolver.resolve(question).unwrap_err();
            assert_eq!(error.to_string(), expected);
        }
    }

    #[test]
    fn preset_answers_by_value() {
        let question = || stages().with_id("stage");
        assert_eq!(preset("stage", "CE-6").resolve(question()).unwrap(), "CE-6");
        assert_eq!(
            preset("stage", "2")
                .resolve(question())
                .unwrap_err()
                .to_string(),
            "Invalid answer for question `stage`: `2` is not one of the options"
        );
    }

    #[test]
    fn preset_forwards_other_questions() {
        let mut resolver = preset("stage", "CE-6");
        assert_eq!(
            resolver.resolve(Inquiry::new().with_id("times").with_default(1)),
            Ok(1)
        );
        assert!(matches!(
            resolver.resolve(Inquiry::<i32>::new()),
            Err(PresetError::Fallback(NoDefault(_)))
        ));

        let io = IoResolver::new("3\n".as_bytes(), Vec::new());
        let mut resolver = PresetResolver::new([("a".to_owned(), "1".to_owned())].into(), io);
        let question = Inquiry::<i32>::new;
        assert_eq!(resolver.resolve(question().with_id("a")).unwrap(), 1);
        assert_eq!(resolver.resolve(question().with_id("b")).unwrap(), 3);
    }

    #[test]
    fn io_uses_default_on_empty_input() {
        let (answer, output) = ask(
            Confirm::new().with_description("test").with_default(true),
            "\n",
        );
        assert!(answer.unwrap());
        assert_eq!(output, "Whether to test [Y/n]: ");
    }

    #[test]
    fn io_asks_again_without_valid_answer() {
        let (answer, output) = ask(Inquiry::<i32>::new().with_description("times"), "\nx\n3\n");
        assert_eq!(answer.unwrap(), 3);
        assert_eq!(
            output,
            "Please input times: An answer is required\n\
             Please input times: Invalid value `x`: invalid digit found in string\n\
             Please input times: "
        );
    }

    #[test]
    fn io_lists_options_once() {
        let question = stages()
            .with_description("a stage")
            .with_default("CE-6".to_owned())
            .unwrap();
        let (answer, output) = ask(question, "3\n1\n");
        assert_eq!(answer.unwrap(), "CE-5");
        assert_eq!(
            output,
            "1. CE-5\n\
             2. CE-6 (LMB) [default]\n\
             Please select a stage [default: CE-6]: Index 3 out of range (1 - 2)\n\
             Please select a stage [default: CE-6]: "
        );
    }

    #[test]
    fn io_other_reads_a_literal_value() {
        let question = stages().allow_custom();
        let (answer, output) = ask(question.clone(), "3\n007\n");
        assert_eq!(answer.unwrap(), "007");
        assert_eq!(
            output,
            "1. CE-5\n\
             2. CE-6 (LMB)\n\
             3. Other...\n\
             Please select one of the options: Please input a custom value: "
        );
        assert_eq!(ask(question.clone(), "2\n").0.unwrap(), "CE-6");
        assert_eq!(ask(question.clone(), "1-7\n").0.unwrap(), "1-7");
        let (answer, _) = ask(question, "3\n");
        assert_eq!(answer.unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn io_retries_custom_values_without_interpreting_indices() {
        let question = Select::new([10, 20]).unwrap().allow_custom();
        let (answer, output) = ask(question.clone(), "4\n3\n\nx\n2\n");
        assert_eq!(answer.unwrap(), 2);
        assert!(output.contains("Index 4 out of range (1 - 3)"));
        assert!(output.contains("An answer is required"));
        assert!(output.contains("Invalid value `x`"));
        assert_eq!(output.matches("3. Other...").count(), 1);
        assert_eq!(ask(question.clone(), "2\n").0.unwrap(), 20);
        assert_eq!(
            ask(question.clone().with_default(5).unwrap(), "3\n\n")
                .0
                .unwrap(),
            5
        );
        assert_eq!(preset("n", "2").resolve(question.with_id("n")).unwrap(), 2);
    }

    #[test]
    fn io_rejects_end_of_input() {
        let (answer, _) = ask(Confirm::new().with_default(true), "");
        assert_eq!(answer.unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
    }
}
