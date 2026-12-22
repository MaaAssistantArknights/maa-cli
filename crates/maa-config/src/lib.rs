//! Config v2: turns a profile into a [`DeviceSpec`](maa_daemon::DeviceSpec).
#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

mod context;
pub mod profile;

pub use context::{PROFILE_PARAMS, Report, TaskContext};
