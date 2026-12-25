use maa_types::{ClientType, TaskType};
use serde_json::{Map, Value};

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

/// The parameters that [`TaskContext::fill`] sets. They cannot be written in a task file.
pub const PROFILE_PARAMS: [&str; 7] = [
    "client_type",
    "account_name",
    "server",
    "report_to_penguin",
    "penguin_id",
    "report_to_yituliu",
    "yituliu_id",
];

impl TaskContext {
    /// Sets the parameters that a type of task takes from the profile.
    ///
    /// Reports are left out if the client has no server to report for. MaaCore would otherwise
    /// report them as results of the CN server.
    pub fn fill(&self, kind: TaskType, params: &mut Map<String, Value>) {
        let mut set = |name: &str, value: Value| {
            params.insert(name.to_owned(), value);
        };

        if matches!(
            kind,
            TaskType::StartUp | TaskType::CloseDown | TaskType::Fight
        ) {
            set("client_type", self.client_type.to_str().into());
        }
        if let (TaskType::StartUp, Some(account)) = (kind, &self.account) {
            set("account_name", account.as_str().into());
        }
        if let (TaskType::Fight | TaskType::Recruit, Some(server)) =
            (kind, self.client_type.server_report())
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

/// Hides most of an account or a report ID, for output that users may share.
pub fn mask(secret: &str) -> String {
    let last = secret.chars().count().saturating_sub(1);
    let mask = |(i, c)| {
        if last > 1 && (i == 0 || i == last) {
            c
        } else {
            '*'
        }
    };
    secret.chars().enumerate().map(mask).collect()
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

    #[test]
    fn masked_text_keeps_at_most_two_characters() {
        for (secret, masked) in [
            ("", ""),
            ("张", "*"),
            ("张三", "**"),
            ("张三丰", "张*丰"),
            ("1234", "1**4"),
        ] {
            assert_eq!(mask(secret), masked);
        }
    }
}
