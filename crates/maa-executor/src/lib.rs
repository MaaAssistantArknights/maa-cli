#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Execute tasks on a device.
//!
//! A [`DeviceSpec`] describes the device and what to load, a [`RunPlan`] describes what to do on
//! it. The progress of a run is a sequence of [`Event`]s, and a [`RunStatus`] sums them up.
//!
//! This crate decides what to run and what to do after a failure. `maa-worker` below it only runs
//! MaaCore in a separate process. Reading the configuration and showing the progress is up to the
//! frontend.
//!
//! `SPEC.md` describes the behavior, and `DESIGN.md` how it works. The execution itself is not
//! implemented yet.

mod detail;
#[cfg_attr(not(test), expect(dead_code, reason = "used by the execution"))]
mod env;
mod plan;
#[cfg_attr(not(test), expect(dead_code, reason = "used by the execution"))]
mod report;
mod spec;
mod status;

pub use detail::{
    DetectedTags, Exploration, ExplorationOutcome, Facility, FightDetail, InfrastDetail,
    InfrastRoom, ItemDrop, RecruitAction, RecruitDetail, RoguelikeDetail, TaskDetail,
};
pub use maa_worker::{Connection, CoreMessage, CoreSpec, OcrDevice};
pub use plan::{AutoReconnect, Finish, RunOptions, RunPlan, SessionPlan, TaskPlan};
pub use spec::{DeviceSpec, Env};
pub use status::{
    Event, Outcome, Phase, RunStatus, SessionStatus, TaskPosition, TaskState, TaskStatus,
};
