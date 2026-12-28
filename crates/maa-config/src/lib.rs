#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! The profiles and task files of config v2, and the `cli.toml` configuration.
//!
//! A [`Profile`](profile::Profile) describes the device and the game client, a
//! [`TaskFile`](task::TaskFile) what to do for each account. Together they become the
//! [`DeviceSpec`](maa_run_types::DeviceSpec) and the [`RunPlan`](maa_run_types::RunPlan) for
//! `maa-executor`, in which all conditions are decided and all questions are answered.
//! [`CLIConfig`](cli::CLIConfig) is the `cli.toml` configuration of `maa-cli`.
//!
//! This crate finds devices and programs on the submitting host.
//! Both v2 files can be deserialized from TOML, YAML or JSON. Finding the files, MaaCore and its
//! resources is up to the caller.

pub mod cli;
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
