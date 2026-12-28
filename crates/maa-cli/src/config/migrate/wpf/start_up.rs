use maa_types::ClientType;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::MigrationSummary;

pub(super) const EXPECTED: &[&str] = &["Name", "IsEnable", "AccountSwitchEnabled"];

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub(super) struct WpfStartUpTask {
    name: String,
    pub(super) is_enable: bool,
    account_switch_enabled: bool,
    /// Absent when the GUI export omits the key.
    #[serde(default)]
    account_name: Option<String>,
    #[serde(flatten)]
    #[allow(dead_code)]
    unknown: Map<String, Value>,
}

impl WpfStartUpTask {
    pub(super) fn report_to(&self, client: ClientType, summary: &mut MigrationSummary) {
        if !self.is_enable {
            summary.disable_task("StartUpTask", Some(self.name.clone()));
        }
        if self.account_switch_enabled && self.account(client).is_none() {
            summary.skip_field("StartUpTask", Some(self.name.clone()), "AccountName");
        }
    }

    /// Returns the account that the GUI switches to.
    pub(super) fn account(&self, client: ClientType) -> Option<&str> {
        let switches = self.is_enable && self.account_switch_enabled && client.can_switch_account();
        self.account_name
            .as_deref()
            .filter(|name| switches && !name.is_empty())
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::{Value, json};

    use super::super::migrate;

    fn convert(queue: Value, client: &str) -> anyhow::Result<Value> {
        let config = maa_json_ext::object!(
            "TaskQueue" => queue,
            "Gui" => json!({"RuntimeSettings": {"ClientType": client}}),
        );
        Ok(migrate(serde_json::from_value(config)?, None)?.0)
    }

    fn login(account: &str) -> Value {
        json!({
            "$type": "StartUpTask", "IsEnable": true,
            "AccountSwitchEnabled": true, "AccountName": account,
        })
    }

    #[test]
    fn start_up_and_accounts() -> anyhow::Result<()> {
        let (login, alt) = (login("main"), login("alt"));
        let award = json!({"$type":"AwardTask"});
        let disabled = json!({"$type":"StartUpTask","IsEnable":false});
        let config = convert(json!([disabled, award]), "Official")?;
        assert_eq!(config["start_game"], false);
        assert_eq!(config["close_game"], false);
        assert_eq!(config["tasks"][0]["type"], "Award");

        let plain = convert(
            json!([{"$type":"StartUpTask","IsEnable":true}, award]),
            "JP",
        )?;
        assert_eq!(plain["start_game"], true);
        assert!(plain.get("sessions").is_none());

        // The GUI ignores the account of a client that cannot switch accounts.
        assert_eq!(convert(json!([login, award]), "JP")?, plain);

        let shared = convert(json!([login, award, disabled, alt, award]), "Bilibili")?;
        assert_eq!(shared["start_game"], true);
        assert_eq!(
            shared["sessions"],
            json!([{"account":"main"},{"account":"alt"}])
        );
        assert_eq!(shared["tasks"], config["tasks"]);

        let separate = convert(json!([login,award,alt,{"$type":"MallTask"}]), "Official")?;
        assert!(separate.get("tasks").is_none());
        assert_eq!(separate["sessions"][0]["tasks"], config["tasks"]);
        assert_eq!(separate["sessions"][1]["tasks"][0]["type"], "Mall");
        Ok(())
    }

    #[test]
    fn invalid_logins() {
        let login = login("main");
        let plain = json!({"$type":"StartUpTask","IsEnable":true});
        let award = json!({"$type":"AwardTask"});
        for queue in [
            json!([award, login, award]),
            json!([login, plain, award]),
            json!([plain, award, plain]),
            json!([login]),
        ] {
            assert!(convert(queue, "Official").is_err());
        }
    }
}
