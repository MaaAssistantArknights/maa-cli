use maa_types::TaskType;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{MigrationSummary, WpfGuiSettings};

pub(super) const EXPECTED: &[&str] = &["Name", "IsEnable", "AccountSwitchEnabled"];

/// maa-cli StartUp task shape written by migration.
#[derive(Debug, Serialize)]
struct CliStartUpTask {
    #[serde(rename = "type")]
    task_type: TaskType,
    #[serde(skip_serializing_if = "str::is_empty")]
    name: String,
    params: CliStartUpParams,
}

#[derive(Debug, Serialize)]
struct CliStartUpParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    start_game_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    account_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    enable: Option<bool>,
}

/// WPF GUI `StartUpTask` (`$type = "StartUpTask"`).
///
/// Task-queue fields combine with [`WpfGuiSettings::runtime_settings`] when
/// converting to [`CliStartUpTask`].
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub(super) struct WpfStartUpTask {
    name: String,
    is_enable: bool,
    account_switch_enabled: bool,
    /// Absent when the GUI export omits the key.
    #[serde(default)]
    account_name: Option<String>,
    #[serde(flatten)]
    #[allow(dead_code)]
    unknown: Map<String, Value>,
}

impl WpfStartUpTask {
    pub(super) fn report_to(&self, gui: &WpfGuiSettings, summary: &mut MigrationSummary) {
        if !self.is_enable {
            summary.disable_task("StartUpTask", Some(self.name.clone()));
        }
        if self.account_switch_enabled && self.account(gui).is_none() {
            summary.skip_field("StartUpTask", Some(self.name.clone()), "AccountName");
        }
    }

    /// Returns the account that the GUI switches to.
    fn account(&self, gui: &WpfGuiSettings) -> Option<&str> {
        let can_switch = gui.client_type().unwrap_or_default().can_switch_account();
        let account = self.account_name.as_deref();
        account.filter(|name| {
            self.is_enable && self.account_switch_enabled && can_switch && !name.is_empty()
        })
    }

    pub(super) fn to_cli_task(&self, gui: &WpfGuiSettings) -> impl Serialize {
        CliStartUpTask {
            task_type: TaskType::StartUp,
            name: self.name.clone(),
            params: CliStartUpParams {
                start_game_enabled: gui.runtime_settings.as_ref().and_then(|r| r.start_game),
                account_name: self.account(gui).map(str::to_owned),
                enable: (!self.is_enable).then_some(false),
            },
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::{Value, json};

    use super::super::migrate;

    fn migrate_start_up(task: Value, runtime: Value) -> (Value, Vec<String>) {
        let mut start_up = json!({"$type": "StartUpTask", "Name": "", "IsEnable": true});
        start_up
            .as_object_mut()
            .unwrap()
            .extend(task.as_object().unwrap().clone());
        let config = json!({
            "TaskQueue": [start_up, {"$type": "AwardTask"}],
            "Gui": {"RuntimeSettings": runtime},
        });
        let (config, summary) = migrate(serde_json::from_value(config).unwrap(), None).unwrap();
        let skipped = summary.skipped_fields.into_iter().map(|field| field.field);
        (serde_json::to_value(config).unwrap(), skipped.collect())
    }

    #[test]
    fn startup_uses_runtime_settings() {
        for (name, client) in [
            ("Official", Some("Official")),
            ("Txwy", Some("txwy")),
            ("EN", Some("YoStarEN")),
            ("JP", Some("YoStarJP")),
            ("KR", Some("YoStarKR")),
            ("", None),
            ("NotAClient", None),
        ] {
            let (config, skipped) = migrate_start_up(
                json!({"AccountSwitchEnabled": false}),
                json!({"ClientType": name, "StartGame": true}),
            );
            let task = json!({"type": "StartUp", "params": {"start_game_enabled": true}});
            assert_eq!(config["tasks"][0], task);
            assert_eq!(
                config.get("client_type"),
                client.map(Value::from).as_ref(),
                "{name}"
            );
            assert!(skipped.is_empty());
        }
    }

    #[test]
    fn account_is_used_when_the_gui_switches_to_it() {
        let account = json!({"AccountSwitchEnabled": true, "AccountName": "main"});
        let (config, skipped) = migrate_start_up(
            account.clone(),
            json!({"ClientType": "Bilibili", "StartGame": false}),
        );
        assert_eq!(
            config["tasks"][0]["params"],
            json!({"start_game_enabled": false, "account_name": "main"})
        );
        assert!(skipped.is_empty());

        let mut disabled = account.clone();
        disabled["IsEnable"] = false.into();
        for (task, client, params) in [
            (json!({"AccountSwitchEnabled": true}), "Official", json!({})),
            (disabled, "Official", json!({"enable": false})),
            // The GUI ignores the account.
            (account, "JP", json!({})),
        ] {
            let (config, skipped) = migrate_start_up(task, json!({"ClientType": client}));
            assert_eq!(config["tasks"][0]["params"], params);
            assert_eq!(skipped, ["AccountName"]);
        }
    }
}
