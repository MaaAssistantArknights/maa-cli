//! Types shared by the frontends and the daemon of maa-cli.
//!
//! A frontend describes a run with a [`RunPlan`]. The daemon executes it and feeds the callbacks of
//! MaaCore to a [`RunTracker`], which keeps the [`RunStatus`] and produces the [`Event`]s sent to
//! subscribers. A [`Reporter`] sends the statistics that MaaCore asks to be reported.
#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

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

pub use detail::{
    DetectedTags, Exploration, ExplorationOutcome, Facility, FightDetail, InfrastDetail,
    InfrastRoom, ItemDrop, RecruitAction, RecruitDetail, RoguelikeDetail, TaskDetail,
};
pub use env::{EnvError, Environment};
pub use maa_worker::{CoreSpec, InstanceOptions, OcrDevice};
pub use plan::{Finish, RunPlan, SessionPlan, TaskPlan};
pub use report::Reporter;
pub use spec::{ConnectionPlan, DeviceId, DeviceSpec};
pub use status::{
    Event, EventBody, Outcome, RunState, RunStatus, SessionStatus, TaskPosition, TaskState,
    TaskStatus,
};
pub use tracker::RunTracker;
