#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

pub mod download;
pub mod error;
#[cfg(any(feature = "zip", feature = "tar"))]
pub mod extract;
pub mod index;
pub mod installer;
pub mod manifest;
pub mod reuse;
pub mod verify;
