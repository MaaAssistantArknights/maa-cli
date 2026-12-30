use std::{borrow::Cow, fmt::Display, io, str::FromStr};

use crate::{Error, Question, Resolver, resolver::TerminalIo};

#[cfg(feature = "serde")]
mod de;

type CowStr = Cow<'static, str>;

pub(crate) trait Prompt: Question {
    fn description(&self) -> Option<&str>;
    fn default_answer(&self) -> Option<Self::Answer>;
    fn parse_literal(&self, value: &str) -> Result<Self::Answer, String>;
    fn ask(&self, terminal: &mut TerminalIo<'_>) -> io::Result<Self::Answer>;
}

macro_rules! builder_methods {
    () => {
        /// Identifier used to look up a preset answer.
        pub fn id(&self) -> Option<&str> {
            self.id.as_deref()
        }

        pub fn with_id(mut self, id: impl Into<CowStr>) -> Self {
            self.id = Some(id.into());
            self
        }

        pub fn with_description(mut self, description: impl Into<CowStr>) -> Self {
            self.description = Some(description.into());
            self
        }

        /// Uses the supplied description only if the question has none.
        pub fn set_default_description(&mut self, description: &str) {
            self.description
                .get_or_insert_with(|| description.to_owned().into());
        }
    };
}

/// Exposes a terminal prompt through the common question interface.
macro_rules! question_methods {
    ($answer:ty) => {
        type Answer = $answer;

        fn id(&self) -> Option<&str> {
            Self::id(self)
        }

        fn set_default_description(&mut self, description: &str) {
            Self::set_default_description(self, description);
        }

        fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<Self::Answer, Error> {
            resolver.resolve(self)
        }
    };
}

/// A yes/no question.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(deny_unknown_fields)
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Confirm {
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    #[cfg_attr(
        feature = "schema",
        schemars(regex(pattern = r"^[^=\s]([^=]*[^=\s])?$"))
    )]
    id: Option<CowStr>,
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    description: Option<CowStr>,
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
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

    pub fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<bool, Error> {
        resolver.resolve(self)
    }
}

impl Question for Confirm {
    question_methods!(bool);
}

impl Prompt for Confirm {
    fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    fn default_answer(&self) -> Option<bool> {
        self.default
    }

    fn parse_literal(&self, value: &str) -> Result<bool, String> {
        match value.to_ascii_lowercase().as_str() {
            "y" | "yes" | "true" => Ok(true),
            "n" | "no" | "false" => Ok(false),
            _ => Err(format!("Invalid value `{value}`, expected yes or no")),
        }
    }

    fn ask(&self, terminal: &mut TerminalIo<'_>) -> io::Result<bool> {
        let description = self.description().unwrap_or("do something");
        let hint = match self.default {
            Some(true) => "Y/n",
            Some(false) => "y/N",
            None => "y/n",
        };
        terminal.read_literal(format_args!("Whether to {description} [{hint}]"), self)
    }
}

/// An open-ended question whose answer is parsed into `T`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Inquiry<T> {
    #[cfg_attr(feature = "serde", serde(default, deserialize_with = "de::id"))]
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    #[cfg_attr(
        feature = "schema",
        schemars(regex(pattern = r"^[^=\s]([^=]*[^=\s])?$"))
    )]
    id: Option<CowStr>,
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    description: Option<CowStr>,
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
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

    pub fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<T, Error>
    where
        T: Clone + Display + FromStr<Err: Display>,
    {
        resolver.resolve(self)
    }
}

impl<T: Clone + Display + FromStr<Err: Display>> Question for Inquiry<T> {
    question_methods!(T);
}

impl<T: Clone + Display + FromStr<Err: Display>> Prompt for Inquiry<T> {
    fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    fn default_answer(&self) -> Option<T> {
        self.default.clone()
    }

    fn parse_literal(&self, value: &str) -> Result<T, String> {
        value
            .parse()
            .map_err(|e| format!("Invalid value `{value}`: {e}"))
    }

    fn ask(&self, terminal: &mut TerminalIo<'_>) -> io::Result<T> {
        let description = self.description().unwrap_or("a value");
        let prompt = match &self.default {
            Some(default) => format!("Please input {description} [default: {default}]"),
            None => format!("Please input {description}"),
        };
        terminal.read_literal(prompt, self)
    }
}

/// An option of a [`Select`] question.
///
/// It is deserialized from a plain value, or from an object with `value` and an optional
/// `description`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize),
    serde(from = "de::RawChoice<T>")
)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    schemars(description = "An option of a question.")
)]
pub struct Choice<T> {
    value: T,
    description: Option<CowStr>,
}

#[cfg(feature = "serde")]
impl<T: serde::Serialize> serde::Serialize for Choice<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;

        let Some(description) = &self.description else {
            return self.value.serialize(serializer);
        };
        let mut choice = serializer.serialize_struct("Choice", 2)?;
        choice.serialize_field("value", &self.value)?;
        choice.serialize_field("description", description)?;
        choice.end()
    }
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
/// value, even if it looks like an index. Empty input does not select the default there.
/// Preset answers are always values, so reordering the options does not change their meaning.
///
/// It is deserialized from `options` and the optional `id`, `description`, `default_index` and
/// `allow_custom`, with the same rules as [`Self::new`] and [`Self::with_default_index`].
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize, serde::Serialize),
    serde(try_from = "de::RawSelect<T>")
)]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    schemars(description = "A question answered by choosing one of several options.")
)]
pub struct Select<T> {
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    id: Option<CowStr>,
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    description: Option<CowStr>,
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    default_index: Option<usize>,
    #[cfg_attr(feature = "serde", serde(rename = "options"))]
    choices: Vec<Choice<T>>,
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "std::ops::Not::not"))]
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
        self.default_index = Some(index);
        Some(self)
    }
}

#[derive(Debug, PartialEq)]
enum Selection<T> {
    Value(T),
    Other,
}

impl<T: Clone + Display + FromStr<Err: Display> + PartialEq> Select<T> {
    pub fn resolve(&self, resolver: &mut Resolver<'_>) -> Result<T, Error> {
        resolver.resolve(self)
    }

    fn parse_selection(&self, input: &str) -> Result<Selection<T>, String> {
        let Ok(index) = input.parse::<usize>() else {
            return self.parse_literal(input).map(Selection::Value);
        };
        let len = self.choices.len() + usize::from(self.allow_custom);
        if !(1..=len).contains(&index) {
            return Err(format!("Index {index} out of range (1 - {len})"));
        }
        if index > self.choices.len() {
            return Ok(Selection::Other);
        }
        Ok(Selection::Value(self.choices[index - 1].value.clone()))
    }
}

impl<T: Clone + Display + FromStr<Err: Display> + PartialEq> Question for Select<T> {
    question_methods!(T);
}

impl<T: Clone + Display + FromStr<Err: Display> + PartialEq> Prompt for Select<T> {
    fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    fn default_answer(&self) -> Option<T> {
        self.default_index
            .map(|i| self.choices[i - 1].value.clone())
    }

    fn parse_literal(&self, value: &str) -> Result<T, String> {
        let answer = value
            .parse()
            .map_err(|e| format!("Invalid value `{value}`: {e}"))?;
        if self.allow_custom || self.choices.iter().any(|choice| choice.value == answer) {
            Ok(answer)
        } else {
            Err(format!("`{value}` is not one of the options"))
        }
    }

    fn ask(&self, terminal: &mut TerminalIo<'_>) -> io::Result<T> {
        let writer = &mut *terminal.writer;
        for (i, choice) in self.choices.iter().enumerate() {
            write!(writer, "{}. {}", i + 1, choice.value)?;
            if let Some(description) = &choice.description {
                write!(writer, " ({description})")?;
            }
            if self.default_index == Some(i + 1) {
                write!(writer, " [default]")?;
            }
            writeln!(writer)?;
        }
        if self.allow_custom {
            writeln!(writer, "{}. Other...", self.choices.len() + 1)?;
        }

        let description = self.description().unwrap_or("one of the options");
        let prompt = match self.default_index {
            Some(i) => format!("Please select {description} by number [Enter for option {i}]"),
            None => format!("Please select {description} by number"),
        };
        let selection = terminal.read(
            prompt,
            || self.default_answer().map(Selection::Value),
            |input| self.parse_selection(input),
        )?;
        match selection {
            Selection::Value(value) => Ok(value),
            Selection::Other => terminal.read(
                "Please input a custom value",
                || None,
                |input| self.parse_literal(input),
            ),
        }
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
            assert_eq!(Confirm::new().parse_literal(value), Ok(true));
        }
        for value in ["n", "No", "FALSE"] {
            assert_eq!(Confirm::new().parse_literal(value), Ok(false));
        }
        assert!(Confirm::new().parse_literal("maybe").is_err());
    }

    #[test]
    fn inquiry_can_be_retried_after_invalid_input() {
        let question = Inquiry::<i32>::new().with_default(1);
        assert_eq!(
            question.parse_literal("x"),
            Err("Invalid value `x`: invalid digit found in string".to_owned())
        );
        assert_eq!(question.parse_literal("42"), Ok(42));
        assert_eq!(question.default_answer(), Some(1));
    }

    #[test]
    fn select_prompt_accepts_index_and_value() {
        let question = stages();
        for input in ["2", "CE-6"] {
            assert_eq!(
                question.parse_selection(input),
                Ok(Selection::Value("CE-6".to_owned()))
            );
        }
        for input in ["0", "3", "CE-7"] {
            assert!(question.parse_selection(input).is_err(), "{input}");
        }
        let question = question.allow_custom();
        assert_eq!(question.parse_selection("3"), Ok(Selection::Other));
        assert_eq!(
            question.parse_selection("CE-7"),
            Ok(Selection::Value("CE-7".to_owned()))
        );
    }

    #[test]
    fn select_preset_accepts_value_only() {
        assert_eq!(stages().parse_literal("CE-6").unwrap(), "CE-6");
        assert!(stages().parse_literal("2").is_err());

        let numbers = Select::new([10, 20]).unwrap();
        assert_eq!(numbers.parse_literal("20"), Ok(20));
        assert!(numbers.parse_literal("2").is_err());
        assert_eq!(numbers.parse_selection("2"), Ok(Selection::Value(20)));
    }

    #[test]
    fn select_rejects_invalid_construction() {
        assert!(Select::<i32>::new([] as [i32; 0]).is_none());
        assert!(stages().with_default_index(0).is_none());
        assert!(stages().with_default_index(3).is_none());
        assert!(stages().allow_custom().with_default_index(3).is_none());
    }
}
