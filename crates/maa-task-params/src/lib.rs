#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Typed parameters for MaaCore tasks.
//!
//! Each task module defines the parameters a preset or task file can supply (e.g.
//! [`fight::Params`]) and the parameters sent to MaaCore ([`fight::CoreParams`]). [`TaskParams`]
//! pairs the latter with the task type. Absent fields use MaaCore's defaults. Unknown parameters
//! are rejected.
//!
//! With `template` enabled, `TaskConfig<C>` holds a `TaskTemplate` for each configurable task type.
//! For example, a Fight template combines `fight::Params` and `fight::Inputs` with conditions of
//! type `C`.
//!
//! ```
//! use maa_task_params::{TaskContext, TaskParams, fight};
//! use serde_json::json;
//!
//! let resolved = fight::Params { times: Some(3.try_into().unwrap()), ..Default::default() };
//! let task = TaskParams::from(fight::CoreParams::new(resolved, &TaskContext::default()).unwrap());
//! let params = json!({ "times": 3, "client_type": "Official", "server": "CN" });
//! assert_eq!(json!(task.as_params()), params);
//! assert_eq!(json!(task), json!({ "type": "Fight", "params": params }));
//! ```
//!
//! Tasks with cross-field constraints check them when constructing the final parameters.
//!
//! ```
//! use maa_task_params::{BuildParams, TaskContext, copilot};
//!
//! let mut params = copilot::Params::default();
//! assert!(params.clone().build(&TaskContext::default()).is_err());
//! params.filename = Some("plan.json".into());
//! assert!(params.build(&TaskContext::default()).is_ok());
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

pub use context::{BuildParams, Report, TaskContext};
pub use records::*;
pub use tasks::*;
pub use values::*;

#[cfg(feature = "template")]
mod field;
#[cfg(feature = "template")]
pub mod template;

#[cfg(feature = "template")]
pub use template::{ResolveError, ResolveParams, TaskTemplate};
