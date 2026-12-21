use maa_types::{ClientType, TaskType};
use serde_json::{Map, Value};

/// The settings of a profile that decide the parameters of tasks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskContext {
    pub client_type: ClientType,
    /// The account to log in to if the task file has no sessions.
    pub account: Option<String>,
    /// `None` if reporting is disabled.
    pub penguin: Option<Report>,
    /// `None` if reporting is disabled.
    pub yituliu: Option<Report>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub id: Option<String>,
}

/// Parameters filled by [`TaskContext::fill`], which cannot be written in a task file.
pub(crate) const PROFILE_PARAMS: [&str; 7] = [
    "client_type",
    "server",
    "report_to_penguin",
    "penguin_id",
    "report_to_yituliu",
    "yituliu_id",
    "account_name",
];

impl TaskContext {
    /// Sets the parameters that the task type takes from the profile, replacing existing values.
    ///
    /// Reports are left disabled for a client without a report server. MaaCore would otherwise
    /// upload its results as those of the CN server.
    pub fn fill(&self, task_type: TaskType, params: &mut Map<String, Value>) {
        let mut set = |name: &str, value: Value| {
            params.insert(name.to_owned(), value);
        };

        if matches!(
            task_type,
            TaskType::StartUp | TaskType::CloseDown | TaskType::Fight
        ) {
            set("client_type", self.client_type.to_str().into());
        }
        if let (TaskType::StartUp, Some(account)) = (task_type, &self.account) {
            set("account_name", account.as_str().into());
        }
        if let (TaskType::Fight | TaskType::Recruit, Some(server)) =
            (task_type, self.client_type.server_report())
        {
            set("server", server.into());
            for (report, switch, id_name) in [
                (&self.penguin, "report_to_penguin", "penguin_id"),
                (&self.yituliu, "report_to_yituliu", "yituliu_id"),
            ] {
                if let Some(Report { id }) = report {
                    set(switch, true.into());
                    if let Some(id) = id {
                        set(id_name, id.as_str().into());
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::json;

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
        let mut params = Map::new();
        context.fill(task_type, &mut params);
        params.into()
    }

    #[test]
    fn each_task_type_gets_only_the_parameters_it_accepts() {
        let context = context(ClientType::YoStarKR);
        for (task_type, expected) in [
            (
                TaskType::StartUp,
                json!({ "client_type": "YoStarKR", "account_name": "1234" }),
            ),
            (TaskType::CloseDown, json!({ "client_type": "YoStarKR" })),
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
            filled(&context, TaskType::StartUp),
            json!({ "client_type": "Official" })
        );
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
        let mut params = Map::new();
        context_with_ids.fill(TaskType::StartUp, &mut params);
        context_with_ids.fill(TaskType::Fight, &mut params);
        let mut filled: Vec<_> = params.keys().map(String::as_str).collect();
        let mut reserved = PROFILE_PARAMS.to_vec();
        filled.sort_unstable();
        reserved.sort_unstable();
        assert_eq!(filled, reserved);
    }
}
