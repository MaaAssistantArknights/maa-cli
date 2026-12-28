#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! The profiles and task files of config v2.
//!
//! A [`Profile`](profile::Profile) describes the device and the game client, a
//! [`TaskFile`](task::TaskFile) what to do for each account. Together they become the
//! [`DeviceSpec`](maa_run_types::DeviceSpec) and the [`RunPlan`](maa_run_types::RunPlan) for
//! `maa-executor`, in which all conditions are decided and all questions are answered.
//!
//! This crate finds devices and programs on the submitting host.
//! Both files can be deserialized from TOML, YAML or JSON. Finding the files, MaaCore and its
//! resources is up to the caller.

mod context;
pub mod profile;
#[cfg(any(test, feature = "schema"))]
#[cfg_attr(coverage_nightly, coverage(off))]
mod schema;
pub mod task;
mod version;

pub use context::{Report, TaskContext};
pub use maa_task_params::PROFILE_PARAMS;
#[cfg(feature = "schema")]
pub use schema::schemas;
