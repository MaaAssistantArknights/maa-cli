#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Run MaaCore in a separate process.
//!
//! MaaCore cannot reliably unload its resources, can crash, and cannot cancel a connection attempt.
//! A process of its own solves all three: it can be thrown away and replaced at any time.
//!
//! [`Launcher`] starts the process, [`Worker`] controls it and [`Events`] receives what MaaCore
//! reports. [`serve`] is the entry point of the process itself.
//!
//! One worker is one process with one MaaCore instance for one device. It knows how to connect, to
//! run a task and to tell when the task has really ended. What to run, whether a task succeeded and
//! who may use the device is up to its owner.
//!
//! Both sides are expected to be the same build. `SPEC.md` describes what this crate guarantees,
//! and `DESIGN.md` how it works.

mod error;
#[cfg(any(test, feature = "testing"))]
#[cfg_attr(coverage_nightly, coverage(off))]
pub mod fake;
mod lock;
mod protocol;
mod serve;
#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod testing;
mod types;
mod worker;

pub use error::{Error, Lost, Rejected, Result};
pub use lock::lock_shared;
pub use maa_callback::{ReportRequest, ReportTarget};
pub use maa_run_types::{Connection, CoreEvent, CoreSpec, OcrDevice};
pub use serve::serve;
pub use types::{Event, Frame, Task};
pub use worker::{Events, Launcher, Worker};
