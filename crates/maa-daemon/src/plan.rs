use maa_types::TaskType;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Everything needed to execute a run on one device, without conditions or questions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunPlan {
    /// Whether to start the external environment if it is not running. The run fails otherwise.
    #[serde(default = "default_start_env")]
    pub start_env: bool,
    /// Executed in order. A failed session does not prevent the next one.
    pub sessions: Vec<SessionPlan>,
    /// What to do after all sessions, even if some of them failed. Skipped if the run is
    /// cancelled.
    #[serde(default)]
    pub finish: Finish,
}

fn default_start_env() -> bool {
    true
}

/// Tasks that are skipped together if the setup fails, usually those of one account.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionPlan {
    /// Only used for display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Executed alone, usually to log in. The tasks are skipped if it fails.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<TaskPlan>,
    /// Added to MaaCore together. A failed task does not prevent the next one.
    #[serde(default)]
    pub tasks: Vec<TaskPlan>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskPlan {
    /// Only used for display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub task_type: TaskType,
    /// Passed to MaaCore unchanged.
    #[serde(default)]
    pub params: Map<String, Value>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Finish {
    #[default]
    KeepRunning,
    CloseGame,
    /// Stop the external environment, which ends the game as well.
    StopEnv,
    /// Stop the external environment if this run started it, otherwise only close the game.
    StopEnvIfStarted,
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn deserialize_plan() {
        let plan: RunPlan = serde_json::from_value(json!({
            "sessions": [{
                "name": "main",
                "setup": { "task_type": "StartUp", "params": { "account_name": "1234" } },
                "tasks": [{ "task_type": "Fight", "params": { "stage": "1-7" } }],
            }],
            "finish": "StopEnvIfStarted",
        }))
        .unwrap();

        assert!(plan.start_env);
        assert_eq!(plan.finish, Finish::StopEnvIfStarted);
        let session = &plan.sessions[0];
        assert_eq!(session.setup.as_ref().unwrap().task_type, TaskType::StartUp);
        assert_eq!(session.tasks[0].params["stage"], "1-7");

        let json = serde_json::to_value(&plan).unwrap();
        assert_eq!(serde_json::from_value::<RunPlan>(json).unwrap(), plan);
    }

    #[test]
    fn keep_everything_running_by_default() {
        let plan: RunPlan = serde_json::from_value(json!({ "sessions": [] })).unwrap();
        assert_eq!(plan.finish, Finish::KeepRunning);
    }

    #[test]
    fn reject_unknown_fields() {
        for plan in [
            json!({ "sessions": [], "close_game": true }),
            json!({ "sessions": [{ "account": "1234" }] }),
            json!({ "sessions": [{ "tasks": [{ "task_type": "Fight", "if": {} }] }] }),
        ] {
            assert!(serde_json::from_value::<RunPlan>(plan).is_err());
        }
    }
}
