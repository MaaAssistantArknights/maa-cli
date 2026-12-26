#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Share devices between several programs.
//!
//! A [`Daemon`] executes the [`Submission`]s for each device one after the other, and keeps the
//! device open for a while if the game goes on. Every program can see the runs as [`RunInfo`],
//! follow them with [`Notifications`] and cancel them.
//!
//! What a run does is up to `maa-executor`. Reading the configuration, installing MaaCore and
//! showing the progress is up to the clients.
//!
//! `SPEC.md` describes the behavior, and `DESIGN.md` how it works.

mod daemon;
mod error;
mod queue;
mod resources;
mod runs;
#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod testing;

pub use daemon::{Daemon, Submission, SubmittedRun, WhenBusy};
pub use error::{Error, Result};
pub use runs::{Notification, Notifications, RunId, RunInfo, RunMessage, Waiting};
