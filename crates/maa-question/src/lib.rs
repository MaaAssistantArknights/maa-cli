#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Typed CLI questions with preset, batch and interactive answers.
//!
//! [`Askable`] associates an answer type with its supported [`Question`]. [`Input<bool>`](Input)
//! is a [`Confirm`], while [`Input<String>`](Input) is an [`Ask`] that accepts either free text or
//! a selection from a list.
//!
//! [`Confirm`], [`Inquiry`] and [`Select`] each return their own answer type. A [`Resolver`]
//! looks up a preset by question ID, then asks on the terminal or uses the default in batch
//! mode if the preset is missing.
//!
//! ```
//! use maa_question::{Confirm, Error, Inquiry, Resolver};
//!
//! fn settings(resolver: &mut Resolver<'_>) -> Result<(i32, bool), Error> {
//!     let times = Inquiry::new().with_id("times").resolve(resolver)?;
//!     let notify = Confirm::new()
//!         .with_description("notify on completion")
//!         .with_default(false)
//!         .resolve(resolver)?;
//!     Ok((times, notify))
//! }
//!
//! let answers = [("times".to_owned(), "3".to_owned())].into();
//! let mut resolver = Resolver::batch().with_presets(answers);
//!
//! assert_eq!(settings(&mut resolver)?, (3, false));
//! assert!(matches!(
//!     settings(&mut Resolver::batch()),
//!     Err(Error::NoDefault(_))
//! ));
//! # Ok::<(), Error>(())
//! ```
//!
//! ## Feature Flags
//!
//! - `serde`: Serialize and deserialize questions
//! - `schema`: Generate JSON Schemas of questions via `schemars`, implies `serde`

mod input;
mod question;
mod resolver;

pub use input::{Ask, Askable, Input, Question};
pub use question::{Choice, Confirm, Inquiry, Select};
pub use resolver::{Error, Resolver};
