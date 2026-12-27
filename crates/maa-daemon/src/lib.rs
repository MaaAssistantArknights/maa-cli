#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Share devices between several programs.
//!
//! A [`Daemon`] executes the [`Submission`]s for each device one after the other, and keeps the
//! device open for a while if the game goes on. Every program can see the runs as [`RunInfo`],
//! follow them with [`Notifications`] and cancel them. [`serve`] makes this available to the
//! [`Client`]s in other processes.
//!
//! What a run does is up to `maa-executor`. Reading the configuration, installing MaaCore and
//! showing the progress is up to the clients.
//!
//! `SPEC.md` describes the behavior, and `DESIGN.md` how it works.

mod client;
mod daemon;
mod error;
mod protocol;
mod queue;
mod resources;
mod runs;
mod server;
mod socket;
#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod testing;

pub use client::{Client, ClientError, RemoteRun};
pub use daemon::{Daemon, Submission, SubmittedRun, WhenBusy};
pub use error::{Error, Result};
pub use maa_run_types::{RunId, RunInfo, RunMessage, Waiting};
pub use protocol::PROTOCOL;
pub use runs::{Notification, Notifications};
pub use server::serve;
pub use socket::Listener;
