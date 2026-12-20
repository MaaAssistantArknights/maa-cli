#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Typed questions and the resolvers that answer them.
//!
//! A [`Question`] describes how to prompt for and interpret an answer. A [`Resolver`] decides
//! where the answer comes from:
//!
//! - [`IoResolver`] prompts on a reader and a writer.
//! - [`BatchResolver`] uses default answers only.
//! - [`PresetResolver`] answers questions by id and forwards the others to another resolver.
//!
//! ```
//! use maa_question::{BatchResolver, Confirm, Inquiry, PresetResolver, Resolver};
//!
//! fn settings<R: Resolver>(resolver: &mut R) -> Result<(i32, bool), R::Error> {
//!     let times = resolver.resolve(Inquiry::new().with_id("times"))?;
//!     let notify = resolver.resolve(
//!         Confirm::new()
//!             .with_description("notify on completion")
//!             .with_default(false),
//!     )?;
//!     Ok((times, notify))
//! }
//!
//! let answers = [("times".to_owned(), "3".to_owned())].into();
//! let mut resolver = PresetResolver::new(answers, BatchResolver);
//!
//! assert_eq!(settings(&mut resolver), Ok((3, false)));
//! assert!(settings(&mut BatchResolver).is_err());
//! ```

mod question;
mod resolver;

pub use question::{Choice, Confirm, Inquiry, PromptAction, Question, Select};
pub use resolver::{BatchResolver, IoResolver, NoDefault, PresetError, PresetResolver, Resolver};
