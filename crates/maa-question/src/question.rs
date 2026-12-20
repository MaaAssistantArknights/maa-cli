use std::{
    borrow::Cow,
    fmt::Display,
    io::{self, Write},
    str::FromStr,
};

type CowStr = Cow<'static, str>;

/// A CLI question with a typed answer.
pub trait Question {
    type Answer;

    /// Identifier used to look up a preset answer.
    fn id(&self) -> Option<&str>;

    /// Text describing what is asked.
    fn description(&self) -> Option<&str>;

    /// Returns the default answer if one is available.
    fn default_answer(&self) -> Option<Self::Answer>;

    /// Reads a literal answer, ignoring terminal shortcuts such as menu indices.
    fn interpret_value(&self, value: &str) -> Result<Self::Answer, String>;

    /// Writes text shown once before the first prompt.
    #[expect(unused_variables, reason = "No preamble by default")]
    fn write_preamble(&self, writer: &mut dyn Write) -> io::Result<()> {
        Ok(())
    }

    /// Writes the prompt, which is repeated until the question is answered.
    fn write_prompt(&self, writer: &mut dyn Write) -> io::Result<()>;

    /// Interprets a non-empty line, including any terminal shortcuts.
    fn interpret(&self, input: &str) -> PromptAction<Self::Answer> {
        self.interpret_value(input).into()
    }
}

/// How to proceed after reading a line of terminal input.
#[derive(Debug, PartialEq)]
pub enum PromptAction<T> {
    Answer(T),
    /// Show the error and repeat the prompt.
    Retry(String),
    /// Read a literal answer, bypassing menu shortcuts even on retries.
    Custom,
}

impl<T> From<Result<T, String>> for PromptAction<T> {
    fn from(result: Result<T, String>) -> Self {
        match result {
            Ok(answer) => Self::Answer(answer),
            Err(message) => Self::Retry(message),
        }
    }
}

macro_rules! builder_methods {
    () => {
        pub fn with_id(mut self, id: impl Into<CowStr>) -> Self {
            self.id = Some(id.into());
            self
        }

        pub fn with_description(mut self, description: impl Into<CowStr>) -> Self {
            self.description = Some(description.into());
            self
        }
    };
}

macro_rules! question_methods {
    () => {
        fn id(&self) -> Option<&str> {
            self.id.as_deref()
        }

        fn description(&self) -> Option<&str> {
            self.description.as_deref()
        }
    };
}

/// A yes/no question.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Confirm {
    id: Option<CowStr>,
    description: Option<CowStr>,
    default: Option<bool>,
}

impl Confirm {
    builder_methods!();

    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_default(mut self, default: bool) -> Self {
        self.default = Some(default);
        self
    }
}

impl Question for Confirm {
    type Answer = bool;

    question_methods!();

    fn default_answer(&self) -> Option<bool> {
        self.default
    }

    fn interpret_value(&self, value: &str) -> Result<bool, String> {
        match value.to_ascii_lowercase().as_str() {
            "y" | "yes" | "true" => Ok(true),
            "n" | "no" | "false" => Ok(false),
            _ => Err(format!("Invalid value `{value}`, expected yes or no")),
        }
    }

    fn write_prompt(&self, writer: &mut dyn Write) -> io::Result<()> {
        let description = self.description().unwrap_or("do something");
        let hint = match self.default {
            Some(true) => "Y/n",
            Some(false) => "y/N",
            None => "y/n",
        };
        write!(writer, "Whether to {description} [{hint}]")
    }
}

/// An open-ended question whose answer is parsed into `T`.
#[derive(Debug, Clone, PartialEq)]
pub struct Inquiry<T> {
    id: Option<CowStr>,
    description: Option<CowStr>,
    default: Option<T>,
}

impl<T> Default for Inquiry<T> {
    fn default() -> Self {
        Self {
            id: None,
            description: None,
            default: None,
        }
    }
}

impl<T> Inquiry<T> {
    builder_methods!();

    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_default(mut self, default: T) -> Self {
        self.default = Some(default);
        self
    }
}

impl<T: Clone + Display + FromStr<Err: Display>> Question for Inquiry<T> {
    type Answer = T;

    question_methods!();

    fn default_answer(&self) -> Option<T> {
        self.default.clone()
    }

    fn interpret_value(&self, value: &str) -> Result<T, String> {
        value
            .parse()
            .map_err(|e| format!("Invalid value `{value}`: {e}"))
    }

    fn write_prompt(&self, writer: &mut dyn Write) -> io::Result<()> {
        let description = self.description().unwrap_or("a value");
        write!(writer, "Please input {description}")?;
        if let Some(default) = &self.default {
            write!(writer, " [default: {default}]")?;
        }
        Ok(())
    }
}

/// An option of a [`Select`] question.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice<T> {
    value: T,
    description: Option<CowStr>,
}

impl<T> Choice<T> {
    pub fn new(value: T) -> Self {
        Self {
            value,
            description: None,
        }
    }

    pub fn with_description(mut self, description: impl Into<CowStr>) -> Self {
        self.description = Some(description.into());
        self
    }
}

impl<T> From<T> for Choice<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

/// A question answered by choosing one of several options.
///
/// The terminal treats input that parses as a [`usize`] as a 1-based menu index. It reads
/// other input as a value. With [`Self::allow_custom`], choosing Other prompts for a literal
/// value, even if it looks like an index.
/// Preset answers are always values, so reordering the options does not change their meaning.
#[derive(Debug, Clone, PartialEq)]
pub struct Select<T> {
    id: Option<CowStr>,
    description: Option<CowStr>,
    default_index: Option<usize>,
    choices: Vec<Choice<T>>,
    allow_custom: bool,
}

impl<T> Select<T> {
    builder_methods!();

    /// Creates a question from its options, or returns `None` if there are none.
    pub fn new<C: Into<Choice<T>>>(choices: impl IntoIterator<Item = C>) -> Option<Self> {
        let choices: Vec<_> = choices.into_iter().map(Into::into).collect();
        (!choices.is_empty()).then_some(Self {
            id: None,
            description: None,
            default_index: None,
            choices,
            allow_custom: false,
        })
    }

    /// Accepts values that are not among the options.
    pub fn allow_custom(mut self) -> Self {
        self.allow_custom = true;
        self
    }

    /// Sets the default by its 1-based menu number.
    ///
    /// Returns `None` for zero or an index outside the listed choices, including Other.
    pub fn with_default_index(mut self, index: usize) -> Option<Self> {
        if !(1..=self.choices.len()).contains(&index) {
            return None;
        }
        self.default_index = Some(index - 1);
        Some(self)
    }
}

impl<T: Clone + Display + FromStr<Err: Display> + PartialEq> Question for Select<T> {
    type Answer = T;

    question_methods!();

    fn default_answer(&self) -> Option<T> {
        self.default_index.map(|i| self.choices[i].value.clone())
    }

    fn interpret_value(&self, value: &str) -> Result<T, String> {
        let answer = value
            .parse()
            .map_err(|e| format!("Invalid value `{value}`: {e}"))?;
        if self.allow_custom || self.choices.iter().any(|choice| choice.value == answer) {
            Ok(answer)
        } else {
            Err(format!("`{value}` is not one of the options"))
        }
    }

    fn interpret(&self, input: &str) -> PromptAction<T> {
        let Ok(index) = input.parse::<usize>() else {
            return self.interpret_value(input).into();
        };
        let len = self.choices.len() + usize::from(self.allow_custom);
        if !(1..=len).contains(&index) {
            return PromptAction::Retry(format!("Index {index} out of range (1 - {len})"));
        }
        if index > self.choices.len() {
            return PromptAction::Custom;
        }
        PromptAction::Answer(self.choices[index - 1].value.clone())
    }

    fn write_preamble(&self, writer: &mut dyn Write) -> io::Result<()> {
        for (i, choice) in self.choices.iter().enumerate() {
            write!(writer, "{}. {}", i + 1, choice.value)?;
            if let Some(description) = &choice.description {
                write!(writer, " ({description})")?;
            }
            if self.default_index == Some(i) {
                write!(writer, " [default]")?;
            }
            writeln!(writer)?;
        }
        if self.allow_custom {
            writeln!(writer, "{}. Other...", self.choices.len() + 1)?;
        }
        Ok(())
    }

    fn write_prompt(&self, writer: &mut dyn Write) -> io::Result<()> {
        let description = self.description().unwrap_or("one of the options");
        write!(writer, "Please select {description} by number")?;
        if let Some(i) = self.default_index {
            write!(writer, " [Enter for option {}]", i + 1)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn stages() -> Select<String> {
        Select::new(["CE-5".to_owned(), "CE-6".to_owned()]).unwrap()
    }

    #[test]
    fn default_is_optional() {
        assert_eq!(
            Confirm::new().with_default(false).default_answer(),
            Some(false)
        );
        assert_eq!(Inquiry::new().with_default(1).default_answer(), Some(1));
        assert_eq!(Inquiry::<i32>::new().default_answer(), None);
    }

    #[test]
    fn confirm_values() {
        for value in ["y", "Yes", "TRUE"] {
            assert_eq!(Confirm::new().interpret_value(value), Ok(true));
        }
        for value in ["n", "No", "FALSE"] {
            assert_eq!(Confirm::new().interpret_value(value), Ok(false));
        }
        assert!(Confirm::new().interpret_value("maybe").is_err());
    }

    #[test]
    fn inquiry_can_be_retried_after_invalid_input() {
        let question = Inquiry::<i32>::new().with_default(1);
        assert_eq!(
            question.interpret_value("x"),
            Err("Invalid value `x`: invalid digit found in string".to_owned())
        );
        assert_eq!(question.interpret_value("42"), Ok(42));
        assert_eq!(question.default_answer(), Some(1));
    }

    #[test]
    fn select_prompt_accepts_index_and_value() {
        let question = stages();
        for input in ["2", "CE-6"] {
            assert_eq!(
                question.interpret(input),
                PromptAction::Answer("CE-6".to_owned())
            );
        }
        for input in ["0", "3", "CE-7"] {
            assert!(
                matches!(question.interpret(input), PromptAction::Retry(_)),
                "{input}"
            );
        }
        let question = question.allow_custom();
        assert_eq!(question.interpret("3"), PromptAction::Custom);
        assert_eq!(
            question.interpret("CE-7"),
            PromptAction::Answer("CE-7".to_owned())
        );
    }

    #[test]
    fn select_preset_accepts_value_only() {
        assert_eq!(stages().interpret_value("CE-6").unwrap(), "CE-6");
        assert!(stages().interpret_value("2").is_err());

        let numbers = Select::new([10, 20]).unwrap();
        assert_eq!(numbers.interpret_value("20"), Ok(20));
        assert!(numbers.interpret_value("2").is_err());
        assert_eq!(numbers.interpret("2"), PromptAction::Answer(20));
    }

    #[test]
    fn select_rejects_invalid_construction() {
        assert!(Select::<i32>::new([] as [i32; 0]).is_none());
        assert!(stages().with_default_index(0).is_none());
        assert!(stages().with_default_index(3).is_none());
        assert!(stages().allow_custom().with_default_index(3).is_none());
    }
}
