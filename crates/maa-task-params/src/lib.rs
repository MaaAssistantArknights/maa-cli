#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Typed parameters for MaaCore tasks.
//!
//! A [`TaskParams`] holds a task type and the values supplied by a preset or task file.
//! [`TaskParams::build`] adds settings from the device and the run when sending a task to MaaCore.
//! Absent fields use MaaCore's defaults. Unknown parameters are rejected.
//!
//! ```
//! use maa_task_params::{Task, TaskContext, fight};
//! use serde_json::json;
//!
//! let params = fight::Params { times: Some(3.try_into().unwrap()), ..Default::default() };
//! let task = params.into_task().unwrap();
//! assert_eq!(json!(task), json!({ "type": "Fight", "params": { "times": 3 } }));
//! let context = TaskContext { client_type: Default::default(), report: &Default::default() };
//! assert_eq!(json!(task.build(context)), json!({ "times": 3, "client_type": "Official", "server": "CN" }));
//! ```
//!
//! Tasks with cross-field constraints check them when constructing the final parameters.
//!
//! ```
//! use maa_task_params::{Task, copilot};
//!
//! let mut params = copilot::Params::default();
//! assert!(params.clone().into_task().is_err());
//! params.filename = Some("plan.json".into());
//! assert!(params.into_task().is_ok());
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

pub use context::{Report, ReportConfig, TaskContext};
pub use records::*;
pub use tasks::*;
pub use values::*;

#[cfg(feature = "template")]
mod field;
#[cfg(feature = "template")]
pub mod template;

#[cfg(feature = "template")]
pub use template::{ResolveError, ResolveParams, TaskTemplate};
