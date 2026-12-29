//! Commands that execute a single task with a profile of config v2.

use std::path::PathBuf;

use anyhow::Result;
use maa_task_params::Resolved;

use crate::context::AppContext;

/// The arguments of a command that executes a single task in the game as it is.
pub trait Preset {
    /// The MaaCore task built by this command.
    type Resolved: Resolved;

    /// Converts the arguments to parameters, except for those that the profile sets.
    async fn into_resolved(self, cx: &PresetContext<'_>) -> Result<Self::Resolved>;
}

/// Everything besides its arguments that a command can depend on.
pub struct PresetContext<'a> {
    pub app: &'a AppContext,
    /// The `resource` directories.
    pub resources: &'a [PathBuf],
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
fn params(preset: impl Preset) -> Result<serde_json::Value> {
    let params = crate::worker::block_on(preset.into_resolved(&PresetContext {
        app: &AppContext::for_test_at(std::path::Path::new("test")),
        resources: &[],
    }))??;
    let params = params.inject(&Default::default());
    Ok(serde_json::to_value(params.as_params())?)
}
