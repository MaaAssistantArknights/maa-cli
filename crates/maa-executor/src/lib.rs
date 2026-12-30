#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Execute tasks on a device.
//!
//! An [`Executor`] opens a [`Device`]. The [`DeviceSpec`] describes which one and what to load,
//! and a [`RunPlan`] describes what to do on it. Each execution is a [`Run`], which goes on by
//! itself. Its progress is a sequence of [`Event`]s, and a [`RunStatus`] sums them up.
//!
//! This crate decides what to run and what to do after a failure. `maa-worker` below it only runs
//! MaaCore in a separate process. Reading the configuration and showing the progress is up to the
//! frontend.
//!
//! `SPEC.md` describes the behavior, and `DESIGN.md` how it works.

mod connection;
mod control;
mod device;
mod env;
mod error;
mod remaining;
mod report;
mod run;
#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod testing;

pub use control::DeviceLock;
pub use device::{Device, Executor, address_dir, device_dir};
pub use env::EnvError;
pub use error::{Error, Result};
pub use maa_run_types::{
    AutoReconnect, Behavior, Connection, CoreSpec, DetectedTags, DeviceKind, DeviceSpec, EnvPlan,
    Exploration, ExplorationOutcome, Facility, FightDetail, InfrastDetail, InfrastRoom, ItemDrop,
    Login, OcrDevice, Outcome, Phase, RecruitAction, RecruitDetail, Report, ReportConfig,
    RoguelikeDetail, RunEvent, RunEvent as Event, RunPlan, RunStatus, SessionPlan, SessionStatus,
    StopEnv, TaskDetail, TaskParams, TaskPlan, TaskPosition, TaskState, TaskStatus, callback,
};
pub use maa_worker::{Error as WorkerError, Frame, Launcher, Lost, Rejected};
pub use run::{Events, Run};
