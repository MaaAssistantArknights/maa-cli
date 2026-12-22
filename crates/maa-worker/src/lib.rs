#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Run MaaCore in a separate worker process.
//!
//! A worker process loads MaaCore once and hosts at most one [`Assistant`](maa_core::Assistant).
//! It only carries out the calls it receives. Deciding what to run, when to stop and how to clean
//! up belongs to the process that owns the [`Worker`].
//!
//! MaaCore keeps its options and resources for the lifetime of the process, cannot be unloaded
//! reliably, and cannot cancel a connection attempt. Ending the process solves all of these, so a
//! worker can be thrown away and replaced at any time:
//!
//! - [`Worker`] owns one process. Dropping it kills the process.
//! - [`WorkerSlot`] keeps a worker between runs and replaces it when the process-wide settings have
//!   changed.
//! - [`serve`] is the entry point of the worker process itself.
//!
//! A worker locks what it uses until its process ends: the files listed in [`CoreSpec::locks`],
//! and the device given to [`Worker::lock_device`]. [`DeviceLock`] is the same device lock for
//! processes that need no worker.
//!
//! Both sides are expected to be the same build. The messages between them are private.

mod client;
mod error;
mod lock;
mod protocol;
mod server;
mod slot;
#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod testing;

pub use client::{Launcher, Timeouts, Worker};
pub use error::{CallError, Error, Result};
pub use lock::DeviceLock;
pub use protocol::{Callback, Connection, CoreSpec, InstanceOptions, OcrDevice};
pub use server::serve;
pub use slot::WorkerSlot;
