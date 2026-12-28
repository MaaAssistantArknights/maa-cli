#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Typed parameters for MaaCore tasks.
//!
//! A task such as [`Fight`] serializes to the parameter object MaaCore expects. A [`TaskParams`]
//! additionally identifies the task. Absent fields use MaaCore's defaults. Unknown fields from
//! newer versions survive a round trip in `extra`.
//!
//! ```
//! use maa_task_params::{Fight, TaskParams};
//! use serde_json::json;
//!
//! let task = TaskParams::from(Fight { times: Some(3.try_into().unwrap()), ..Fight::default() });
//! assert_eq!(json!(task.as_params()), json!({ "times": 3 }));
//! assert_eq!(json!(task), json!({ "type": "Fight", "params": { "times": 3 } }));
//! ```
//!
//! ## Feature flags
//!
//! - `template` adds the task files' parameter, input and override types and their resolution.
//! - `schema` derives JSON Schemas of the enabled types.

#[macro_use]
mod macros;
mod records;
mod tasks;
mod validate;
mod values;

pub use records::*;
pub use tasks::*;
pub use values::*;

/// A parameter object with the task type expected by MaaCore.
pub trait Task: Into<TaskParams> + serde::Serialize {
    /// The task type sent alongside the parameter object.
    const KIND: maa_types::TaskType;
}

#[cfg(feature = "template")]
mod field;
#[cfg(feature = "template")]
mod input;
#[cfg(all(feature = "template", feature = "schema"))]
mod schema;
#[cfg(feature = "template")]
pub mod template;

#[cfg(feature = "template")]
pub use input::*;
#[cfg(feature = "template")]
pub use template::Parameters;

// Serde otherwise treats an explicit null like an omitted field.
fn present<'de, T: serde::Deserialize<'de>, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}
