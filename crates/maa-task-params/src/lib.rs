#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Typed parameters for MaaCore tasks.
//!
//! A task such as [`Fight`] serializes to the parameter object MaaCore expects. A [`TaskParams`]
//! additionally identifies the task. Absent fields use MaaCore's defaults. Unknown fields from
//! newer versions survive a round trip in `extra`.
//!
//! ```
//! use maa_task_params::{Fight, TaskContext, TaskParams, fight};
//! use serde_json::json;
//!
//! let resolved = fight::Resolved { times: Some(3.try_into().unwrap()), ..Default::default() };
//! let task = TaskParams::from(Fight::new(resolved, &TaskContext::default()));
//! let params = json!({ "times": 3, "client_type": "Official", "server": "CN" });
//! assert_eq!(json!(task.as_params()), params);
//! assert_eq!(json!(task), json!({ "type": "Fight", "params": params }));
//! ```
//!
//! Related fields are grouped in Rust and serialized as ordinary MaaCore parameters.
//!
//! ```
//! use maa_task_params::{ParadoxCopilot, ParadoxList, paradox_copilot::Source};
//! use serde_json::json;
//!
//! let plan = ParadoxCopilot {
//!     enable: None,
//!     source: Source::list(ParadoxList::Paths(vec!["plan.json".into()])),
//!     extra: serde_json::Map::new(),
//! };
//! assert_eq!(json!(plan), json!({"list": ["plan.json"]}));
//! ```
//!
//! ## Feature flags
//!
//! - `template` adds questions, overrides and task file resolution.
//! - `schema` derives JSON Schemas of the enabled types.

#[macro_use]
mod macros;
mod constraints;
mod context;
mod records;
mod tasks;
mod values;

pub use context::{Report, Resolved, TaskContext};
pub use records::*;
pub use tasks::*;
pub use values::*;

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
pub use template::{ResolveError, Template};

// Serde otherwise treats an explicit null like an omitted field.
fn present<'de, T: serde::Deserialize<'de>, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}
