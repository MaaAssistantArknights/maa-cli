#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Data shared by producers and consumers of MaaCore run progress.
//!
//! A [`CoreEvent`] reports an observation. The executor adds the task position and its own
//! decisions to produce [`RunEvent`]s. Given an initial [`RunStatus`], apply every event in
//! order to reproduce the status. A daemon subscriber instead uses [`RunInfo`] snapshots:
//! [`RunMessage`]s are for display and can be missed.
//!
//! Enable `plan` to prepare a run, its initial status and the parameters of `run.submit`,
//! or `device` for device settings alone. Plans may contain account names and credentials.
//! Keep them out of public progress.

mod core;
mod detail;
#[cfg(feature = "device")]
mod device;
mod info;
mod mask;
#[cfg(feature = "plan")]
mod plan;
mod status;

pub use core::{
    ConnectionEvent, ConnectionFailure, CoreEvent, Depot, Facility, OperBox, Operator,
    OwnedOperator, Room, StageDrop,
};

pub use detail::{
    DetectedTags, Exploration, ExplorationOutcome, FightDetail, InfrastDetail, InfrastRoom,
    ItemDrop, RecruitAction, RecruitDetail, RoguelikeDetail, TaskDetail,
};
#[cfg(feature = "device")]
pub use device::{Connection, CoreSpec, DeviceSpec, Env, OcrDevice};
pub use info::{RunId, RunInfo, RunMessage, Waiting};
#[cfg(feature = "plan")]
pub use maa_task_params::TaskParams;
#[cfg(feature = "device")]
pub use maa_types::{ClientType, TouchMode};
pub use maa_types::{MessageKind, TaskType};
pub use mask::mask;
#[cfg(feature = "plan")]
pub use plan::{
    AutoReconnect, Behavior, EnvPlan, Login, RunPlan, SessionPlan, StopEnv, Submission, TaskPlan,
    WhenBusy,
};
pub use status::{
    Outcome, Phase, RunEvent, RunStatus, SessionStatus, TaskPosition, TaskState, TaskStatus,
};
