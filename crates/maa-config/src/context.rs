use maa_task_params::TaskParams;
use maa_types::ClientType;

/// The settings of a profile that become parameters of tasks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskContext {
    /// The client of the game.
    pub client_type: ClientType,
    /// The account to log in to, or `None` to stay with the current one.
    pub account: Option<String>,
    /// The settings for reports to Penguin Statistics, or `None` if they are disabled.
    pub penguin: Option<Report>,
    /// The settings for reports to Yituliu, or `None` if they are disabled.
    pub yituliu: Option<Report>,
}

/// The settings for reports to a website.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The user to report as, or `None` to report anonymously.
    pub id: Option<String>,
}

impl TaskContext {
    /// Sets the parameters that a type of task takes from the profile.
    ///
    /// Reports are left out if the client has no server to report for. MaaCore would otherwise
    /// report them as results of the CN server.
    pub fn fill(&self, params: &mut TaskParams) {
        macro_rules! set_reports {
            ($task:ident) => {
                if let Some(server) = self.client_type.server_report() {
                    $task.server = Some(server.to_owned());
                    if let Some(report) = &self.penguin {
                        $task.report_to_penguin = Some(true);
                        $task.penguin_id.clone_from(&report.id);
                    }
                    if let Some(report) = &self.yituliu {
                        $task.report_to_yituliu = Some(true);
                        $task.yituliu_id.clone_from(&report.id);
                    }
                }
            };
        }

        match params {
            TaskParams::Fight(task) => {
                task.client_type = Some(self.client_type.to_str().to_owned());
                set_reports!(task);
            }
            TaskParams::Recruit(task) => set_reports!(task),
            _ => {}
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_task_params::PROFILE_PARAMS;
    use maa_types::TaskType;
    use serde_json::{Map, Value, json};

    use super::*;

    fn context(client_type: ClientType) -> TaskContext {
        TaskContext {
            client_type,
            account: Some("1234".to_owned()),
            penguin: Some(Report {
                id: Some("p".to_owned()),
            }),
            yituliu: Some(Report { id: None }),
        }
    }

    fn filled(context: &TaskContext, task_type: TaskType) -> Value {
        let mut params = TaskParams::from_params(task_type, Map::new()).unwrap();
        context.fill(&mut params);
        json!(params.as_params())
    }

    #[test]
    fn each_task_type_gets_only_the_parameters_it_accepts() {
        let context = context(ClientType::YoStarKR);
        for (task_type, expected) in [
            (
                TaskType::Fight,
                json!({
                    "client_type": "YoStarKR",
                    "server": "KR",
                    "report_to_penguin": true,
                    "penguin_id": "p",
                    "report_to_yituliu": true,
                }),
            ),
            (
                TaskType::Recruit,
                json!({
                    "server": "KR",
                    "report_to_penguin": true,
                    "penguin_id": "p",
                    "report_to_yituliu": true,
                }),
            ),
            (TaskType::Mall, json!({})),
            (TaskType::Copilot, json!({})),
        ] {
            assert_eq!(filled(&context, task_type), expected, "{task_type}");
        }
    }

    #[test]
    fn disabled_settings_are_omitted() {
        let context = TaskContext::default();
        assert_eq!(
            filled(&context, TaskType::Fight),
            json!({ "client_type": "Official", "server": "CN" })
        );
    }

    #[test]
    fn nothing_is_reported_without_a_report_server() {
        let context = context(ClientType::Txwy);
        assert_eq!(
            filled(&context, TaskType::Fight),
            json!({ "client_type": "txwy" })
        );
        assert_eq!(filled(&context, TaskType::Recruit), json!({}));
    }

    #[test]
    fn every_filled_parameter_is_reserved() {
        let context = context(ClientType::Official);
        let mut context_with_ids = context.clone();
        context_with_ids.yituliu = context.penguin.clone();
        let Value::Object(params) = filled(&context_with_ids, TaskType::Fight) else {
            panic!("expected task parameters");
        };
        let mut filled: Vec<_> = params.keys().map(String::as_str).collect();
        let mut reserved = PROFILE_PARAMS.to_vec();
        filled.sort_unstable();
        reserved.sort_unstable();
        assert_eq!(filled, reserved);
    }
}
