use std::{
    collections::HashMap,
    fmt::Display,
    io::{self, BufRead, Write},
};

use crate::question::Question;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("No default answer for {0}")]
    NoDefault(String),
    #[error("Invalid answer for question `{id}`: {message}")]
    InvalidPreset { id: String, message: String },
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Where the answer to a question came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerSource {
    Preset,
    /// The default in batch mode.
    Default,
    /// Including a default accepted with Enter.
    Terminal,
}

/// A question that has been answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answered {
    pub id: Option<String>,
    pub description: Option<String>,
    pub source: AnswerSource,
}

/// Answers questions from a single set of presets and a fallback mode.
///
/// Interactive input is trimmed. Empty input selects the default or repeats the question
/// if there is no default. End of input returns [`io::ErrorKind::UnexpectedEof`] even when
/// a default is available.
pub struct Resolver<'a> {
    presets: HashMap<String, String>,
    fallback: Fallback<'a>,
    heading: Option<String>,
    answered: Vec<Answered>,
}

enum Fallback<'a> {
    Batch,
    Terminal,
    Io(TerminalIo<'a>),
}

impl<'a> Resolver<'a> {
    fn new(fallback: Fallback<'a>) -> Self {
        Self {
            presets: HashMap::new(),
            fallback,
            heading: None,
            answered: Vec::new(),
        }
    }

    /// Use default answers for missing presets, or return [`Error::NoDefault`].
    pub fn batch() -> Self {
        Self::new(Fallback::Batch)
    }

    /// Prompt on the standard streams. Standard input is locked only while asking a question.
    pub fn stdio() -> Self {
        Self::new(Fallback::Terminal)
    }

    /// Prompt on a supplied reader and writer.
    pub fn io(reader: &'a mut dyn BufRead, writer: &'a mut dyn Write) -> Self {
        Self::new(Fallback::Io(TerminalIo { reader, writer }))
    }

    /// Replace the preset answers, keyed by question ID.
    ///
    /// Presets are trimmed and parsed as literal values each time a question is resolved.
    /// An invalid preset returns [`Error::InvalidPreset`] without trying the fallback.
    pub fn with_presets(mut self, presets: HashMap<String, String>) -> Self {
        self.set_presets(presets);
        self
    }

    /// Like [`Self::with_presets`], for a resolver that answers several groups of questions.
    pub fn set_presets(&mut self, presets: HashMap<String, String>) {
        self.presets = presets;
    }

    /// Print a line before the next prompt, to tell what the questions are about.
    ///
    /// Nothing is printed if no prompt follows. `None` drops a heading not printed yet.
    pub fn set_heading(&mut self, heading: Option<String>) {
        self.heading = heading;
    }

    /// Remove and return the questions answered so far, in the order they were asked.
    pub fn take_answered(&mut self) -> Vec<Answered> {
        std::mem::take(&mut self.answered)
    }

    pub(crate) fn resolve<Q: Question>(&mut self, question: &Q) -> Result<Q::Answer, Error> {
        let (answer, source) = self.answer(question)?;
        self.answered.push(Answered {
            id: question.id().map(str::to_owned),
            description: question.description().map(str::to_owned),
            source,
        });
        Ok(answer)
    }

    fn answer<Q: Question>(&mut self, question: &Q) -> Result<(Q::Answer, AnswerSource), Error> {
        if let Some(id) = question.id()
            && let Some(answer) = self.presets.get(id)
        {
            return question
                .parse_literal(answer.trim())
                .map(|answer| (answer, AnswerSource::Preset))
                .map_err(|message| Error::InvalidPreset {
                    id: id.to_owned(),
                    message,
                });
        }

        let answer = match &mut self.fallback {
            Fallback::Batch => {
                return question
                    .default_answer()
                    .map(|answer| (answer, AnswerSource::Default))
                    .ok_or_else(|| {
                        Error::NoDefault(match question.id().or_else(|| question.description()) {
                            Some(name) => format!("question `{name}`"),
                            None => "an unnamed question".to_owned(),
                        })
                    });
            }
            Fallback::Terminal => TerminalIo {
                reader: &mut io::stdin().lock(),
                writer: &mut io::stdout(),
            }
            .ask(question, &mut self.heading)?,
            Fallback::Io(terminal) => terminal.ask(question, &mut self.heading)?,
        };
        Ok((answer, AnswerSource::Terminal))
    }
}

pub(crate) struct TerminalIo<'a> {
    reader: &'a mut dyn BufRead,
    pub(crate) writer: &'a mut dyn Write,
}

impl TerminalIo<'_> {
    fn ask<Q: Question>(
        &mut self,
        question: &Q,
        heading: &mut Option<String>,
    ) -> io::Result<Q::Answer> {
        if let Some(heading) = heading.take() {
            writeln!(self.writer, "{heading}")?;
        }
        question.ask(self)
    }

    pub(crate) fn read_literal<Q: Question>(
        &mut self,
        prompt: impl Display,
        question: &Q,
    ) -> io::Result<Q::Answer> {
        self.read(
            prompt,
            || question.default_answer(),
            |input| question.parse_literal(input),
        )
    }

    pub(crate) fn read<T>(
        &mut self,
        prompt: impl Display,
        default: impl Fn() -> Option<T>,
        parse: impl Fn(&str) -> Result<T, String>,
    ) -> io::Result<T> {
        let mut line = String::new();
        loop {
            write!(self.writer, "{prompt}: ")?;
            self.writer.flush()?;

            line.clear();
            if self.reader.read_line(&mut line)? == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "input ended before the question was answered",
                ));
            }

            let answer = match line.trim() {
                "" => default().ok_or_else(|| "An answer is required".to_owned()),
                input => parse(input),
            };
            match answer {
                Ok(answer) => return Ok(answer),
                Err(message) => writeln!(self.writer, "{message}")?,
            }
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::{Choice, Confirm, Inquiry, Select};

    fn ask<Q: Question>(question: &Q, input: &str) -> (Result<Q::Answer, Error>, String) {
        let mut output = Vec::new();
        let answer = Resolver::io(&mut input.as_bytes(), &mut output).resolve(question);
        // Prompts and error messages are UTF-8.
        (answer, String::from_utf8(output).unwrap())
    }

    fn stages() -> Select<String> {
        Select::new([
            Choice::new("CE-5".to_owned()),
            Choice::new("CE-6".to_owned()).with_description("LMB"),
        ])
        .unwrap()
    }

    fn preset(id: &str, answer: &str) -> Resolver<'static> {
        Resolver::batch().with_presets([(id.to_owned(), answer.to_owned())].into())
    }

    #[test]
    fn batch_requires_default() -> Result<(), Error> {
        assert!(
            Confirm::new()
                .with_default(true)
                .resolve(&mut Resolver::batch())?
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
            let error = question.resolve(&mut Resolver::batch()).unwrap_err();
            assert_eq!(error.to_string(), expected);
        }
        Ok(())
    }

    #[test]
    fn presets_are_reusable_literal_answers() -> Result<(), Error> {
        let question = stages().with_id("stage");
        let mut resolver = preset("stage", "CE-6");
        assert_eq!(question.resolve(&mut resolver)?, "CE-6");
        let inquiry = Inquiry::<String>::new().with_id("stage");
        assert_eq!(inquiry.resolve(&mut resolver)?, "CE-6");
        let error = question.resolve(&mut preset("stage", "2")).unwrap_err();
        assert_eq!(
            error.to_string(),
            "Invalid answer for question `stage`: `2` is not one of the options"
        );
        Ok(())
    }

    #[test]
    fn invalid_preset_skips_prompt_and_default() {
        let question = Inquiry::new().with_id("n").with_default(42);
        let mut reader = "3\n".as_bytes();
        let mut output = Vec::new();
        let mut resolver = Resolver::io(&mut reader, &mut output)
            .with_presets([("n".to_owned(), "bad".to_owned())].into());
        assert!(matches!(
            question.resolve(&mut resolver),
            Err(Error::InvalidPreset { id, .. }) if id == "n"
        ));
        assert_eq!(reader, b"3\n");
        assert!(output.is_empty());
    }

    #[test]
    fn trims_input_but_preserves_defaults() -> Result<(), Error> {
        let question = Inquiry::new()
            .with_id("name")
            .with_default(" default ".to_owned());
        let input = "  A B\t";
        assert_eq!(ask(&question, input).0?, "A B");
        assert_eq!(question.resolve(&mut preset("name", input))?, "A B");
        assert_eq!(ask(&question, "  \n").0?, " default ");
        Ok(())
    }

    #[test]
    fn missing_presets_use_the_selected_fallback() -> Result<(), Error> {
        let mut resolver = preset("stage", "CE-6");
        let times = Inquiry::new().with_id("times").with_default(1);
        assert_eq!(times.resolve(&mut resolver)?, 1);
        assert!(matches!(
            Inquiry::<i32>::new().resolve(&mut resolver),
            Err(Error::NoDefault(_))
        ));

        let mut input = "3\n".as_bytes();
        let mut output = Vec::new();
        let mut resolver = Resolver::io(&mut input, &mut output)
            .with_presets([("a".to_owned(), "1".to_owned())].into());
        let question = Inquiry::<i32>::new;
        assert_eq!(question().with_id("a").resolve(&mut resolver)?, 1);
        assert_eq!(question().with_id("b").resolve(&mut resolver)?, 3);
        Ok(())
    }

    #[test]
    fn answered_questions_are_recorded_with_their_source() -> Result<(), Error> {
        let answered = |id: Option<&str>, description: Option<&str>, source| Answered {
            id: id.map(str::to_owned),
            description: description.map(str::to_owned),
            source,
        };
        let stage = stages().with_id("stage").with_description("a stage");
        let times = Inquiry::new().with_id("times").with_default(1);
        let notify = Confirm::new().with_default(true);

        let mut resolver = preset("stage", "CE-6");
        stage.resolve(&mut resolver)?;
        times.resolve(&mut resolver)?;
        assert!(Inquiry::<i32>::new().resolve(&mut resolver).is_err());
        assert_eq!(resolver.take_answered(), [
            answered(Some("stage"), Some("a stage"), AnswerSource::Preset),
            answered(Some("times"), None, AnswerSource::Default),
        ]);
        assert!(resolver.take_answered().is_empty());

        let mut input = "\n".as_bytes();
        let mut output = io::sink();
        let mut resolver = Resolver::io(&mut input, &mut output);
        notify.resolve(&mut resolver)?;
        assert_eq!(resolver.take_answered(), [answered(
            None,
            None,
            AnswerSource::Terminal
        )]);
        Ok(())
    }

    #[test]
    fn presets_can_be_replaced_between_questions() -> Result<(), Error> {
        let question = Inquiry::new().with_id("n").with_default(0);
        let mut resolver = preset("n", "1");
        assert_eq!(question.resolve(&mut resolver)?, 1);
        resolver.set_presets([("n".to_owned(), "2".to_owned())].into());
        assert_eq!(question.resolve(&mut resolver)?, 2);
        resolver.set_presets(HashMap::new());
        assert_eq!(question.resolve(&mut resolver)?, 0);
        Ok(())
    }

    #[test]
    fn heading_is_printed_once_and_only_before_a_prompt() -> Result<(), Error> {
        let question = Confirm::new()
            .with_id("a")
            .with_description("test")
            .with_default(true);
        let mut input = "\n\n".as_bytes();
        let mut output = Vec::new();
        let mut resolver = Resolver::io(&mut input, &mut output);

        resolver.set_heading(Some("unused".to_owned()));
        resolver.set_presets([("a".to_owned(), "yes".to_owned())].into());
        question.resolve(&mut resolver)?;

        resolver.set_heading(Some("first".to_owned()));
        resolver.set_presets(HashMap::new());
        question.resolve(&mut resolver)?;
        question.resolve(&mut resolver)?;

        assert_eq!(
            String::from_utf8_lossy(&output),
            "first\nWhether to test [Y/n]: Whether to test [Y/n]: "
        );
        Ok(())
    }

    #[test]
    fn io_uses_default_on_empty_input() {
        let (answer, output) = ask(
            &Confirm::new().with_description("test").with_default(true),
            "\n",
        );
        assert!(answer.unwrap());
        assert_eq!(output, "Whether to test [Y/n]: ");
    }

    #[test]
    fn io_asks_again_without_valid_answer() {
        let (answer, output) = ask(&Inquiry::<i32>::new().with_description("times"), "\nx\n3\n");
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
            .with_default_index(2)
            .unwrap();
        let (answer, output) = ask(&question, "3\n1\n");
        assert_eq!(answer.unwrap(), "CE-5");
        assert_eq!(
            output,
            "1. CE-5\n\
             2. CE-6 (LMB) [default]\n\
             Please select a stage by number [Enter for option 2]: Index 3 out of range (1 - 2)\n\
             Please select a stage by number [Enter for option 2]: "
        );
    }

    #[test]
    fn select_default_uses_the_same_number_as_the_menu() -> Result<(), Error> {
        // The menu has two options, so index 1 is valid.
        let question = Select::new([2, 3])
            .unwrap()
            .with_description("medicine")
            .with_default_index(1)
            .unwrap();
        let (answer, output) = ask(&question, "\n");
        assert_eq!(answer?, 2);
        assert!(output.ends_with("Please select medicine by number [Enter for option 1]: "));
        assert_eq!(question.resolve(&mut Resolver::batch())?, 2);
        assert_eq!(ask(&question, "1\n").0?, 2);
        assert_eq!(ask(&question, "2\n").0?, 3);
        Ok(())
    }

    #[test]
    fn only_the_selected_default_is_marked_for_duplicate_values() -> Result<(), Error> {
        // Both choices exist and only the second is the default.
        let question = Select::new([10, 10])
            .unwrap()
            .with_default_index(2)
            .unwrap();
        let (answer, output) = ask(&question, "\n");
        assert_eq!(answer?, 10);
        assert!(output.starts_with("1. 10\n2. 10 [default]\n"));
        Ok(())
    }

    #[test]
    fn io_other_reads_a_literal_value() {
        let question = stages().allow_custom();
        let (answer, output) = ask(&question, "3\n007\n");
        assert_eq!(answer.unwrap(), "007");
        assert_eq!(
            output,
            "1. CE-5\n\
             2. CE-6 (LMB)\n\
             3. Other...\n\
             Please select one of the options by number: Please input a custom value: "
        );
        assert_eq!(ask(&question, "2\n").0.unwrap(), "CE-6");
        assert_eq!(ask(&question, "1-7\n").0.unwrap(), "1-7");
        let (answer, _) = ask(&question, "3\n");
        assert!(
            matches!(answer, Err(Error::Io(error)) if error.kind() == io::ErrorKind::UnexpectedEof)
        );
    }

    #[test]
    fn io_retries_custom_values_without_interpreting_indices() {
        let question = Select::new([10, 20]).unwrap().allow_custom();
        let (answer, output) = ask(&question, "4\n3\n\nx\n2\n");
        assert_eq!(answer.unwrap(), 2);
        assert!(output.contains("Index 4 out of range (1 - 3)"));
        assert!(output.contains("An answer is required"));
        assert!(output.contains("Invalid value `x`"));
        assert_eq!(output.matches("3. Other...").count(), 1);
        assert_eq!(ask(&question, "2\n").0.unwrap(), 20);
        assert_eq!(
            ask(&question.clone().with_default_index(2).unwrap(), "3\n\n")
                .0
                .unwrap(),
            20
        );
        assert_eq!(
            question
                .with_id("n")
                .resolve(&mut preset("n", "2"))
                .unwrap(),
            2
        );
    }

    #[test]
    fn io_rejects_end_of_input() {
        let (answer, _) = ask(&Confirm::new().with_default(true), "");
        assert!(
            matches!(answer, Err(Error::Io(error)) if error.kind() == io::ErrorKind::UnexpectedEof)
        );
    }
}
