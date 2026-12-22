//! Executes tasks on devices for the frontends of maa-cli.
//!
//! A frontend describes a device with a [`DeviceSpec`] and submits a [`RunPlan`] or a single task
//! to a [`Daemon`]. For each device, the daemon executes them in order in a worker process, updates
//! the [`RunStatus`] and sends [`Event`]s to subscribers. It never reads config files.
#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

mod backend;
mod daemon;
mod detail;
mod env;
mod executor;
mod plan;
mod report;
mod run;
mod spec;
mod status;
#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod testing;
mod tracker;

pub use daemon::{Daemon, DeviceInfo, Options, RequestError, RunId, RunInfo, Target};
pub use detail::{
    DetectedTags, Exploration, ExplorationOutcome, Facility, FightDetail, InfrastDetail,
    InfrastRoom, ItemDrop, RecruitAction, RecruitDetail, RoguelikeDetail, TaskDetail,
};
pub use env::{EnvError, Environment};
pub use executor::ExecuteError;
pub use maa_worker::{CoreSpec, InstanceOptions, Launcher, OcrDevice};
pub use plan::{Finish, RunPlan, SessionPlan, TaskPlan};
pub use report::Reporter;
pub use spec::{ConnectionPlan, DeviceId, DeviceSpec};
pub use status::{
    Event, EventBody, Outcome, RunState, RunStatus, SessionStatus, TaskPosition, TaskState,
    TaskStatus,
};
pub use tracker::RunTracker;
