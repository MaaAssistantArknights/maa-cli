#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Task parameters that may ask for input or depend on each other.
//!
//! A parameter is plain data unless it is an object with one of these keys:
//!
//! - `input`: the value is asked for when the task is resolved.
//! - `if`: the parameter is kept only if other parameters have the given values. It must come with
//!   either `input` or `value`.
//!
//! Values inside lists and objects are always plain data.
//!
//! ```yaml
//! stage:
//!   input:
//!     id: stage                 # answered by a preset with the same id
//!     description: a stage to fight
//!     options:
//!       - CE-5
//!       - { value: CE-6, description: LMB }
//!     default_index: 2          # CE-6
//!     allow_custom: true
//! medicine:
//!   if: { stage: CE-6 }
//!   input: { type: int }        # asked again until answered, an error in batch mode
//! series:
//!   if: { stage: CE-6 }
//!   value: 0
//! ```
//!
//! `type` is `bool`, `int`, `float` or `string`. It can be omitted if `default` or `options` tells
//! the type. Integers are `i64`, and a float can be any JSON number. Parameters cannot contain
//! `null`.
//!
//! Use `default` for a plain input. With `options`, use `default_index` instead. It counts
//! from 1 and must refer to a listed option. Reordering options can change the default.
//! Omitting the default makes an answer required.
//!
//! Presets always use the value directly. The value must match a listed option unless
//! `allow_custom: true` is set. In the terminal, choose Other to enter a custom value
//! that looks like a menu index. Other cannot be the default.
//!
//! The names of the parameters themselves are never treated as keys, so a parameter can be called
//! `input` or `if`.
//!
//! ```
//! use maa_question::Resolver;
//! use maa_task_params::ParamsTemplate;
//! use serde_json::{Map, Value, json};
//!
//! let template = serde_json::from_value::<ParamsTemplate>(json!({
//!     "stage": { "input": { "options": ["CE-5", "CE-6"], "default_index": 2 } },
//!     "medicine": { "if": { "stage": "CE-6" }, "value": 3 }
//! }))?;
//! let params: Map<String, Value> = template.resolve(&mut Resolver::batch())?;
//! assert_eq!(params["medicine"], 3);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod input;
mod template;

pub use template::{ParamsTemplate, ParseError, ResolveError};
