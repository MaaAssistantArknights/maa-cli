use maa_types::ClientType;
use serde::{Deserialize, Serialize};

/// Reporting settings shared by all sessions in a run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportConfig {
    /// Report to Penguin Statistics when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub penguin: Option<Report>,
    /// Report to Yituliu when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub yituliu: Option<Report>,
}

impl ReportConfig {
    /// Whether reporting is disabled for both services.
    pub fn is_empty(&self) -> bool {
        self.penguin.is_none() && self.yituliu.is_none()
    }
}

/// The settings for reports to a website.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// The user to report as, or `None` to report anonymously.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

/// Settings used only when rendering a task for MaaCore.
#[derive(Clone, Copy, Debug)]
pub struct TaskContext<'a> {
    /// Client selected for the device.
    pub client_type: ClientType,
    /// Reporting settings of this run.
    pub report: &'a ReportConfig,
}

impl<'a> TaskContext<'a> {
    pub(crate) fn client_type(&self) -> Option<&'static str> {
        Some(self.client_type.to_str())
    }

    pub(crate) fn server(&self) -> Option<&'static str> {
        self.client_type.server_report()
    }

    // Without a report server MaaCore would report these results as CN.
    fn report(&self, settings: &'a Option<Report>) -> Option<&'a Report> {
        self.server()?;
        settings.as_ref()
    }

    pub(crate) fn report_to_penguin(&self) -> Option<bool> {
        self.report(&self.report.penguin).map(|_| true)
    }

    pub(crate) fn penguin_id(&self) -> Option<&'a str> {
        self.report(&self.report.penguin)?.id.as_deref()
    }

    pub(crate) fn report_to_yituliu(&self) -> Option<bool> {
        self.report(&self.report.yituliu).map(|_| true)
    }

    pub(crate) fn yituliu_id(&self) -> Option<&'a str> {
        self.report(&self.report.yituliu)?.id.as_deref()
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::{Task, copilot, fight, mall, recruit};

    fn reports() -> ReportConfig {
        ReportConfig {
            penguin: Some(Report {
                id: Some("p".to_owned()),
            }),
            yituliu: Some(Report { id: None }),
        }
    }

    fn filled(context: TaskContext<'_>, task: impl Task) -> Value {
        json!(task.into_task().unwrap().build(context))
    }

    #[test]
    fn one_plan_can_run_on_different_devices() {
        let task = fight::Params {
            stage: Some("1-7".into()),
            times: Some(3.try_into().unwrap()),
            ..Default::default()
        }
        .into_task()
        .unwrap();
        for (client_type, server) in [(ClientType::Official, "CN"), (ClientType::YoStarKR, "KR")] {
            let context = TaskContext {
                client_type,
                report: &reports(),
            };
            assert_eq!(
                json!(task.build(context)),
                json!({
                    "stage": "1-7", "times": 3, "client_type": client_type.to_str(), "server": server,
                    "report_to_penguin": true, "penguin_id": "p", "report_to_yituliu": true
                })
            );
        }
        assert_eq!(
            json!(task),
            json!({"type":"Fight","params":{"stage":"1-7","times":3}})
        );
    }

    #[test]
    fn each_task_type_gets_only_the_parameters_it_accepts() {
        let context = TaskContext {
            client_type: ClientType::YoStarKR,
            report: &reports(),
        };
        let mut reports = json!({
            "server": "KR",
            "report_to_penguin": true,
            "penguin_id": "p",
            "report_to_yituliu": true,
        });
        assert_eq!(filled(context, recruit::Params::default()), reports);
        reports["client_type"] = json!("YoStarKR");
        assert_eq!(filled(context, fight::Params::default()), reports);
        assert_eq!(filled(context, mall::Params::default()), json!({}));
        let copilot = copilot::Params {
            filename: Some("plan.json".into()),
            ..Default::default()
        };
        assert_eq!(filled(context, copilot), json!({"filename": "plan.json"}));
    }

    #[test]
    fn disabled_settings_are_omitted() {
        let context = TaskContext {
            client_type: ClientType::Official,
            report: &ReportConfig::default(),
        };
        assert_eq!(
            filled(context, fight::Params::default()),
            json!({ "client_type": "Official", "server": "CN" })
        );
    }

    #[test]
    fn nothing_is_reported_without_a_report_server() {
        let context = TaskContext {
            client_type: ClientType::Txwy,
            report: &reports(),
        };
        assert_eq!(
            filled(context, fight::Params::default()),
            json!({ "client_type": "txwy" })
        );
        assert_eq!(filled(context, recruit::Params::default()), json!({}));
    }

    #[test]
    fn injected_fields_cannot_be_set_in_task_files() {
        let mut report = reports();
        report.yituliu = report.penguin.clone();
        let context = TaskContext {
            client_type: ClientType::Official,
            report: &report,
        };
        let params = filled(context, fight::Params::default());
        for (key, value) in params.as_object().unwrap() {
            assert!(
                serde_json::from_value::<fight::Params>(json!({key: value})).is_err(),
                "{key}"
            );
        }
    }
}
