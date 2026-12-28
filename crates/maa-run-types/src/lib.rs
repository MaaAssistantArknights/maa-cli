#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

//! Data shared by producers and consumers of MaaCore run progress.
//!
//! A [`callback::Event`] reports an observation. The executor adds the task position and its own
//! decisions to produce [`RunEvent`]s. Given an initial [`RunStatus`], apply every event in
//! order to reproduce the status. A daemon subscriber instead uses [`RunInfo`] snapshots:
//! [`RunMessage`]s are for display and can be missed.
//!
//! Enable `plan` to prepare a run, its initial status and the parameters of `run.submit`,
//! or `device` for device settings alone. Session names and account switch events can
//! contain account names.

#[cfg(feature = "device")]
mod controller;
mod detail;
#[cfg(feature = "device")]
mod device;
mod info;
#[cfg(feature = "plan")]
mod plan;
mod status;

#[cfg(feature = "device")]
pub use controller::{
    Adb, AdbConnection, AdbTouchMode, AndroidNative, Connection, Controller, LinuxControl,
    LinuxInput, LinuxScreencap, MaaFw, MuMuTouchMode, PlayTools, ScreenResolution, ScreencapMode,
};
pub use detail::{
    DetectedTags, Exploration, ExplorationOutcome, FightDetail, InfrastDetail, InfrastRoom,
    ItemDrop, RecruitAction, RecruitDetail, RoguelikeDetail, TaskDetail,
};
#[cfg(feature = "device")]
pub use device::{
    AvdController, AvdLaunch, CoreSpec, DeviceKind, DeviceSpec, GenericController,
    LdPlayerController, MuMuController, OcrDevice, WaydroidController, WindowsInstance,
};
pub use info::{RunId, RunInfo, RunMessage, Waiting};
pub use maa_callback as callback;
#[cfg(feature = "plan")]
pub use maa_task_params::TaskParams;
#[cfg(feature = "device")]
pub use maa_types::ClientType;
pub use maa_types::{Facility, MessageKind, OperBox, Operator, OwnedOperator, Room, TaskType};
#[cfg(feature = "plan")]
pub use plan::{
    AutoReconnect, Behavior, EnvPlan, Login, RunPlan, SessionPlan, StopEnv, Submission, TaskPlan,
    WhenBusy,
};
pub use status::{
    Outcome, Phase, RunEvent, RunStatus, SessionStatus, TaskPosition, TaskState, TaskStatus,
};
