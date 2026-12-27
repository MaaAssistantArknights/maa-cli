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

mod control;
mod detail;
mod device;
mod env;
mod error;
mod mask;
mod plan;
mod remaining;
mod report;
mod run;
mod spec;
mod status;
#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod testing;

pub use control::DeviceLock;
pub use detail::{
    DetectedTags, Exploration, ExplorationOutcome, Facility, FightDetail, InfrastDetail,
    InfrastRoom, ItemDrop, RecruitAction, RecruitDetail, RoguelikeDetail, TaskDetail,
};
pub use device::{Device, Executor, device_dir};
pub use env::EnvError;
pub use error::{Error, Result};
pub use maa_task_params::TaskParams;
pub use maa_worker::{
    Connection, CoreMessage, CoreSpec, Error as WorkerError, Frame, Launcher, Lost, OcrDevice,
    Rejected,
};
pub use mask::mask;
pub use plan::{AutoReconnect, Behavior, EnvPlan, Login, RunPlan, SessionPlan, StopEnv, TaskPlan};
pub use run::{Events, Run};
pub use spec::{DeviceSpec, Env};
pub use status::{
    Event, Outcome, Phase, RunStatus, SessionStatus, TaskPosition, TaskState, TaskStatus,
};
