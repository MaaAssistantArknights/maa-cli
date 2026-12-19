#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Typed questions and the resolvers that answer them.
//!
//! A [`Question`] describes what is asked and how an answer is read. A [`Resolve`] implementation
//! decides where the answer comes from:
//!
//! - [`IoResolver`] prompts on a reader and a writer.
//! - [`BatchResolver`] uses default answers only.
//! - [`PresetResolver`] answers questions by id and forwards the others to another resolver.
//!
//! ```
//! use maa_question::{BatchResolver, Inquiry, PresetResolver, Resolve};
//!
//! let answers = [("times".to_owned(), "3".to_owned())].into();
//! let mut resolver = PresetResolver::new(answers, BatchResolver);
//!
//! assert_eq!(
//!     resolver
//!         .resolve(Inquiry::<i32>::new().with_id("times"))
//!         .unwrap(),
//!     3
//! );
//! assert_eq!(resolver.resolve(Inquiry::new().with_default(1)).unwrap(), 1);
//! assert!(resolver.resolve(Inquiry::<i32>::new()).is_err());
//! ```

mod question;
mod resolver;

pub use question::{Choice, Confirm, Inquiry, Question, Select};
pub use resolver::{
    BatchResolver, IoResolver, NoDefault, PresetError, PresetResolver, Prompt, PromptAction,
    Resolve,
};
