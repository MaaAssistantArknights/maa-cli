#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Parameters of a task, some of which are asked for when it runs.
//!
//! `params` are passed to MaaCore as they are. `inputs` declare a question for each parameter that
//! is asked for. A parameter cannot be in both.
//!
//! ```yaml
//! params:
//!   series: 0
//!   drops: { "30012": 30 }
//! inputs:
//!   stage:
//!     id: stage                 # answered by a preset with the same id
//!     description: a stage to fight
//!     options:
//!       - CE-5
//!       - { value: CE-6, description: LMB }
//!     default_index: 2          # CE-6
//!     allow_custom: true
//!   medicine: { type: int }     # asked again until answered, an error in batch mode
//! ```
//!
//! `type` is `bool`, `int`, `float` or `string`. It can be omitted if `default` or `options` tells
//! the type. Integers are `i64`, and a float can be any JSON number. Neither a parameter nor a
//! field of an input can be `null`.
//!
//! Use `default` for a plain input. With `options`, use `default_index` instead. It counts
//! from 1 and must refer to a listed option. Reordering options can change the default.
//! Omitting the default makes an answer required.
//!
//! Presets always use the value directly. The value must match a listed option unless
//! `allow_custom: true` is set. In the terminal, choose Other to enter a custom value
//! that looks like a menu index. Other cannot be the default.
//!
//! An override has its own `params` and `inputs`, which are applied before any question is asked:
//!
//! - `params` fix a parameter. If it was an input, it is not asked for and presets do not change
//!   it.
//! - `inputs` change the given fields of an input, such as only its `default`. The type stays the
//!   same unless it is changed too. For a parameter that was not an input, they declare a new one.
//!
//! ```
//! use maa_question::Resolver;
//! use maa_task_params::{ParamsLayer, ParamsTemplate};
//! use serde_json::{Map, Value, json};
//!
//! fn layer(params: Value, inputs: Value) -> Result<ParamsLayer, Box<dyn std::error::Error>> {
//!     let params = serde_json::from_value(params)?;
//!     let inputs = serde_json::from_value(inputs)?;
//!     Ok(ParamsLayer::new(params, inputs)?)
//! }
//!
//! let task = ParamsTemplate::default().with_layer(&layer(
//!     json!({ "series": 0 }),
//!     json!({ "medicine": { "id": "medicine", "default": 0 } }),
//! )?)?;
//! let weekend = task.with_layer(&layer(json!({}), json!({ "medicine": { "default": 3 } }))?)?;
//!
//! let params: Map<String, Value> = weekend.resolve(&mut Resolver::batch())?;
//! assert_eq!(params["medicine"], 3);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! ## Feature Flags
//!
//! - `schema`: Generate JSON Schemas of inputs via `schemars`, see `InputType`

mod input;
#[cfg(feature = "schema")]
mod schema;
mod template;

#[cfg(feature = "schema")]
pub use schema::InputType;
pub use template::{ParamsLayer, ParamsTemplate, ParseError};
