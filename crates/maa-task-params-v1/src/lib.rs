#![cfg_attr(coverage_nightly, feature(coverage_attribute))]
//! # maa-task-params-v1
//!
//! Task parameter templates for configuration v1, including user input and conditional fields.
//!
//! ## Overview
//!
//! This crate provides a two-stage value system designed for interactive configuration:
//!
//! 1. **[`value::MAAValueTemplate`]**: Represents configuration *templates* that may contain:
//!    - User input fields (`Input`, `BoolInput`, `Select`)
//!    - Conditional fields (`Optional`) that depend on other fields
//!    - Regular values (primitives, arrays, objects)
//!
//! 2. **[`serde_json::Value`]** holds the result after inputs and conditions have been resolved.
//!
//! The transformation from template to resolved value happens via
//! [`value::MAAValueTemplate::resolve()`], which:
//! - Queries the user for any required inputs
//! - Evaluates conditional dependencies
//! - Produces a final concrete configuration
//!
//! ## Quick Start
//!
//! ```
//! use maa_task_params_v1::prelude::*;
//! use serde_json::json;
//!
//! let config: MAAValueTemplate = serde_json::from_value(json!({
//!     "name": "my-app",
//!     "debug": false,
//!     "logging": {"deps": {"debug": true}, "level": "verbose"}
//! }))?;
//!
//! let resolved = config.resolve()?;
//! assert_eq!(resolved, json!({"name": "my-app", "debug": false}));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! ## Key Concepts
//!
//! ### User Inputs
//!
//! A field can ask for a value when the template is resolved. In batch mode the default
//! is used. A missing default produces an error.
//!
//! ```
//! use maa_task_params_v1::prelude::*;
//! use serde_json::json;
//!
//! let config: MAAValueTemplate = serde_json::from_value(json!({
//!     "username": {"default": "admin"},
//!     "auto_update": {"default": true},
//!     "theme": {"alternatives": ["light", "dark"], "default_index": 1}
//! }))?;
//! assert!(matches!(config.get("username"), Some(MAAValueTemplate::Input(_))));
//! # Ok::<(), serde_json::Error>(())
//! ```
//!
//! ### Conditional Fields
//!
//! `deps` compares sibling fields against literal values. Every condition must hold
//! before an input is requested.
//!
//! ### Type Safety
//!
//! The type system ensures you can't accidentally use an unresolved template where a
//! resolved value is expected:
//!
//! - **[`value::MAAValueTemplate`]**: Implements `Deserialize` (load from config files),
//! - **[`value::Value`]**: Implements `Serialize` and `Deserialize` (load and write a generic
//!   value).
//!
//! This prevents bugs where templates might be used directly without resolution.
//!
//! ## Architecture
//!
//! ```text
//! ┌──────────────────┐
//! │   Config File    │
//! │ (JSON/YAML/TOML) │
//! └────────┬─────────┘
//!          │ Deserialize
//!          ▼
//! ┌──────────────────┐
//! │ MAAValueTemplate │  ◄── Contains Input, Optional variants
//! └────────┬─────────┘
//!          │ resolve()
//!          │ • Query user inputs
//!          │ • Evaluate conditionals
//!          │ • Topological sort dependencies
//!          ▼
//! ┌──────────────┐
//! │  JSON Value  │  ◄── Contains only concrete data
//! └──────┬───────┘
//!        │ Serialize / Deserialize
//!        ▼
//! ┌──────────────┐
//! │  JSON String │
//! │   or Struct  │
//! └──────────────┘
//! ```
//!
//! ## Module Organization
//!
//! - [`value`]: Core [`value::MAAValueTemplate`] and [`value::Value`] types
//! - [`map`]: Map operations trait ([`MapOps`](map::MapOps))
//! - [`mod@array`]: Array operations trait ([`ArrayOps`](array::ArrayOps))
//! - [`convert`]: Type conversion traits ([`AsPrimitive`](convert::AsPrimitive),
//!   [`TryAs`](convert::TryAs))
//! - [`input`]: Input value definitions
//! - [`userinput`]: User input types and traits
//! - [`primitive`]: Primitive value types
//! - [`error`]: Error types
//! - [`prelude`]: Common imports for convenience
//!
//! ## Feature Flags
//!
//! - `schema`: Enable JSON schema generation support via `schemars`

pub use maa_json_ext::Outcome;

pub mod array;
pub mod convert;
pub mod error;
pub mod input;
pub mod map;
pub mod primitive;
pub mod userinput;
pub mod value;

/// Convenience re-exports for common types and traits.
///
/// This module provides a single import point for the most commonly used items from the
/// `maa-task-params-v1` crate. Import this module to quickly get started without having to
/// enumerate individual imports.
///
/// # Usage
///
/// ```
/// use maa_task_params_v1::prelude::*;
///
/// // Now you have access to all the common types and traits
/// let config: MAAValueTemplate = serde_json::from_str(r#"{"count":42}"#)?;
/// assert_eq!(config.get_typed::<i32>("count"), Some(42));
/// # Ok::<(), serde_json::Error>(())
/// ```
///
/// # Exports
///
/// ## Core Types
///
/// - [`MAAValueTemplate`]: Configuration templates that may contain user inputs and conditional
///   fields
/// - [`Value`]: Fully resolved values containing only concrete data
/// - [`MAAPrimitive`](crate::primitive::MAAPrimitive): Primitive value types (bool, int, float,
///   string)
/// - [`MAAInput`](crate::input::MAAInput): Input value definitions
///
/// ## User Input Types
///
/// - [`Input`](crate::userinput::Input): Generic user input with default value
/// - [`BoolInput`](crate::userinput::BoolInput): Boolean user input
/// - [`Select`](crate::userinput::Select): Selection from alternatives
/// - [`Selectable`](crate::userinput::Selectable): Trait for selectable types
/// - [`UserInput`](crate::userinput::UserInput): Trait for user input types
/// - [`ValueWithDesc`](crate::userinput::ValueWithDesc): Value with description
/// - [`SelectD`](crate::userinput::SelectD): type alias for `Select<ValueWithDesc<_>>`
///
/// ## Traits
///
/// - [`ArrayOps`](crate::array::ArrayOps): Operations on array-like values
/// - [`MapOps`](crate::map::MapOps): Operations on map-like values (get, insert, merge, etc.)
/// - [`AsPrimitive`](crate::convert::AsPrimitive): Convert to primitive types
/// - [`TryAs`](crate::convert::TryAs): Try to convert to a specific type
///
/// [`Value`]: serde_json::Value
/// [`MAAValueTemplate`]: crate::value::MAAValueTemplate
pub mod prelude {
    pub use crate::{
        array::ArrayOps,
        convert::{AsPrimitive, TryAs},
        input::MAAInput,
        map::MapOps,
        primitive::MAAPrimitive,
        userinput::{BoolInput, Input, Select, SelectD, Selectable, UserInput, ValueWithDesc},
        value::{MAAValueTemplate, Value},
    };
}
