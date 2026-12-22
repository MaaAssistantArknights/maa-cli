//! Config v2: turns a profile into a [`DeviceSpec`](maa_daemon::DeviceSpec) and a task file into
//! the sessions of a [`RunPlan`](maa_daemon::RunPlan).
#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

mod context;
pub mod profile;
#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod schema;
pub mod task;

pub use context::{PROFILE_PARAMS, Report, TaskContext};
