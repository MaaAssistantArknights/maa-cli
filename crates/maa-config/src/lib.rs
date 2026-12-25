#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! The profiles of config v2.
//!
//! A [`Profile`](profile::Profile) describes the device and the game client. It becomes the
//! [`DeviceSpec`](maa_executor::DeviceSpec) for `maa-executor`.

mod context;
pub mod profile;
mod version;

pub use context::{PROFILE_PARAMS, Report, TaskContext, mask};
