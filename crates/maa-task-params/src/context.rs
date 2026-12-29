use maa_types::{ClientType, TaskType};

use crate::TaskParams;

/// Task parameters supplied by a preset or task file.
pub trait Parameters {
    /// The corresponding MaaCore task.
    const KIND: TaskType;

    /// Builds a task with the profile settings it accepts.
    ///
    /// # Errors
    ///
    /// Returns an error if the combination of parameters is invalid.
    fn build(self, context: &TaskContext) -> Result<TaskParams, &'static str>;
}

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
    pub(crate) fn client_type(&self) -> Option<String> {
        Some(self.client_type.to_str().to_owned())
    }

    pub(crate) fn server(&self) -> Option<String> {
        self.client_type.server_report().map(str::to_owned)
    }

    // Without a report server MaaCore would report these results as CN.
    fn report<'a>(&self, settings: &'a Option<Report>) -> Option<&'a Report> {
        self.client_type.server_report()?;
        settings.as_ref()
    }

    pub(crate) fn report_to_penguin(&self) -> Option<bool> {
        self.report(&self.penguin).map(|_| true)
    }

    pub(crate) fn penguin_id(&self) -> Option<String> {
        self.report(&self.penguin)?.id.clone()
    }

    pub(crate) fn report_to_yituliu(&self) -> Option<bool> {
        self.report(&self.yituliu).map(|_| true)
    }

    pub(crate) fn yituliu_id(&self) -> Option<String> {
        self.report(&self.yituliu)?.id.clone()
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::{PROFILE_PARAMS, copilot, fight, mall, recruit};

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

    fn filled(context: &TaskContext, task: impl Parameters) -> Value {
        json!(task.build(context).unwrap().as_params())
    }

    #[cfg(feature = "template")]
    #[test]
    fn resolved_fight_can_use_different_profiles() {
        use std::path::Path;

        use crate::{Fight, Template};

        let template: fight::Params = serde_json::from_value(json!({"stage": "1-7"})).unwrap();
        let inputs = serde_json::from_value(json!({"times": {"default": 3}})).unwrap();
        let mut resolver = maa_question::Resolver::batch();
        let resolved = template
            .resolve(&inputs, &mut resolver, Path::new(""), |_, _| {})
            .unwrap()
            .unwrap();

        for (client, server) in [(ClientType::Official, "CN"), (ClientType::YoStarKR, "KR")] {
            let params = Fight::new(resolved.clone(), &context(client));
            assert_eq!(params.stage.as_deref(), Some("1-7"));
            assert_eq!(params.times.unwrap().get(), 3);
            assert_eq!(params.client_type.as_deref(), Some(client.to_str()));
            assert_eq!(params.server.as_deref(), Some(server));
        }
    }

    #[test]
    fn each_task_type_gets_only_the_parameters_it_accepts() {
        let context = context(ClientType::YoStarKR);
        let mut reports = json!({
            "server": "KR",
            "report_to_penguin": true,
            "penguin_id": "p",
            "report_to_yituliu": true,
        });
        assert_eq!(filled(&context, recruit::Params::default()), reports);
        reports["client_type"] = json!("YoStarKR");
        assert_eq!(filled(&context, fight::Params::default()), reports);
        assert_eq!(filled(&context, mall::Params::default()), json!({}));
        let copilot = copilot::Params {
            filename: Some("plan.json".into()),
            ..Default::default()
        };
        assert_eq!(filled(&context, copilot), json!({"filename": "plan.json"}));
    }

    #[test]
    fn disabled_settings_are_omitted() {
        let context = TaskContext::default();
        assert_eq!(
            filled(&context, fight::Params::default()),
            json!({ "client_type": "Official", "server": "CN" })
        );
    }

    #[test]
    fn nothing_is_reported_without_a_report_server() {
        let context = context(ClientType::Txwy);
        assert_eq!(
            filled(&context, fight::Params::default()),
            json!({ "client_type": "txwy" })
        );
        assert_eq!(filled(&context, recruit::Params::default()), json!({}));
    }

    #[test]
    fn every_filled_parameter_is_reserved() {
        let context = context(ClientType::Official);
        let mut context_with_ids = context.clone();
        context_with_ids.yituliu = context.penguin.clone();
        let Value::Object(params) = filled(&context_with_ids, fight::Params::default()) else {
            panic!("expected task parameters");
        };
        let mut filled: Vec<_> = params.keys().map(String::as_str).collect();
        let mut reserved = PROFILE_PARAMS.to_vec();
        filled.sort_unstable();
        reserved.sort_unstable();
        assert_eq!(filled, reserved);
    }
}
