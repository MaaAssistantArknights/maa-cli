//! Commands that execute a single task with a profile of config v2.

use std::path::PathBuf;

use anyhow::Result;
use maa_json_ext::{Value, object};
use maa_types::TaskType;

use crate::context::AppContext;

/// A command that executes a single task.
pub trait Preset {
    fn to_task_type(&self) -> TaskType;

    /// Converts the arguments to parameters, except for those that the profile sets.
    fn into_parameters(self, cx: &PresetContext<'_>) -> Result<Value>;
}

/// Everything besides its arguments that a command can depend on.
pub struct PresetContext<'a> {
    pub app: &'a AppContext,
    /// The `resource` directories.
    pub resources: &'a [PathBuf],
}

pub struct StartUp;

impl Preset for StartUp {
    fn to_task_type(&self) -> TaskType {
        TaskType::StartUp
    }

    fn into_parameters(self, _: &PresetContext<'_>) -> Result<Value> {
        Ok(object!("start_game_enabled" => true))
    }
}

pub struct CloseDown;

impl Preset for CloseDown {
    fn to_task_type(&self) -> TaskType {
        TaskType::CloseDown
    }

    fn into_parameters(self, _: &PresetContext<'_>) -> Result<Value> {
        Ok(object!())
    }
}

mod fight;
pub use fight::FightParams;

mod copilot;
pub use copilot::{CopilotParams, ParadoxCopilotParams, SSSCopilotParams};

mod roguelike;
pub use roguelike::RoguelikeParams;

mod reclamation;
pub use reclamation::ReclamationParams;

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
fn parameters(preset: impl Preset) -> Result<Value> {
    preset.into_parameters(&PresetContext {
        app: &AppContext::for_test_at(std::path::Path::new("test")),
        resources: &[],
    })
}
