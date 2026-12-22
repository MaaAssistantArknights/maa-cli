//! Profiles: the device, the game client, the default account and the reports.

mod adb;
mod connection;
mod error;
mod installation;

use connection::{Connection, Lifecycle};
pub use error::Error;
pub use installation::Installation;
use maa_daemon::{CoreSpec, DeviceSpec, Finish, InstanceOptions, OcrDevice};
use maa_types::ClientType;
use serde::Deserialize;

use crate::{Report, TaskContext};

/// A profile of config v2.
///
/// Deserializing rejects unknown fields and settings that cannot work together.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(try_from = "RawProfile")]
pub struct Profile {
    context: TaskContext,
    connection: Connection,
    behavior: Behavior,
    ocr: Option<OcrDevice>,
    user_resource: bool,
}

/// Command line options that take precedence over the profile.
#[derive(Clone, Debug, Default)]
pub struct Overrides {
    pub address: Option<String>,
    /// Load the resources of the user even if the profile does not.
    pub user_resource: bool,
    /// Do not reconnect even if the profile does.
    pub no_auto_reconnect: bool,
}

impl Profile {
    /// Fails if an address is given for Waydroid, which never uses a configured one.
    pub fn apply(&mut self, overrides: Overrides) -> Result<(), Error> {
        if let Some(address) = overrides.address {
            self.connection.set_address(address)?;
        }
        self.user_resource |= overrides.user_resource;
        self.behavior.auto_reconnect &= !overrides.no_auto_reconnect;
        Ok(())
    }

    /// Whether a run may start the external environment.
    pub fn start_env(&self) -> bool {
        self.connection.lifecycle() != Some(Lifecycle::Manual)
    }

    /// What to do after a run, where `close_game` is the setting of the task file.
    pub fn finish(&self, close_game: bool) -> Finish {
        if !close_game {
            return Finish::KeepRunning;
        }
        match self.connection.lifecycle() {
            Some(Lifecycle::Auto) => Finish::StopEnvIfStarted,
            Some(Lifecycle::Managed) => Finish::StopEnv,
            Some(Lifecycle::Keep | Lifecycle::Manual) | None => Finish::CloseGame,
        }
    }

    /// Whether the resources of the user are loaded, see [`Installation::user_resource`].
    pub fn uses_user_resource(&self) -> bool {
        self.user_resource
    }

    pub fn task_context(&self) -> TaskContext {
        self.context.clone()
    }

    /// Resolve all paths, addresses and defaults.
    ///
    /// For an `ADB` connection without an address, this runs `adb devices` and fails unless exactly
    /// one device is online.
    pub fn device_spec(&self, installation: &Installation) -> Result<DeviceSpec, Error> {
        let client_type = self.context.client_type;
        Ok(DeviceSpec {
            core: CoreSpec {
                library: installation.library.clone(),
                user_dir: installation.user_dir.clone(),
                ocr: self.ocr.clone(),
                resources: installation.resource_parents(
                    self.user_resource,
                    client_type.to_resource(),
                    self.connection.platform_resource(),
                )?,
                locks: installation.locks.clone(),
            },
            instance: InstanceOptions {
                deployment_with_pause: self.behavior.deployment_with_pause,
                client_type: Some(client_type),
                ..self.connection.instance_options()
            },
            connection: self.connection.plan(adb::online_device)?,
            auto_reconnect: self.behavior.auto_reconnect,
            profile: Some(installation.profile.clone()),
        })
    }
}

/// The format of the file, before checking settings that depend on each other.
#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[cfg_attr(
    test,
    schemars(title = "Profile of maa-cli", description = "Version 2")
)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawProfile {
    #[cfg_attr(test, schemars(schema_with = "crate::schema::version"))]
    version: Version,
    /// The client of the game
    #[serde(default)]
    #[cfg_attr(test, schemars(schema_with = "crate::schema::client_type"))]
    client_type: ClientType,
    /// The account to log in to if the task file has no sessions
    #[cfg_attr(test, schemars(regex(pattern = r"\S")))]
    account: Option<String>,
    /// How to connect to the device
    connection: Connection,
    #[serde(default)]
    behavior: Behavior,
    #[serde(default)]
    advanced: Advanced,
    /// Services that collect statistics about drops and recruitments
    #[serde(default)]
    report: Reports,
    /// The JSON Schema for editors, ignored by maa-cli
    #[serde(rename = "$schema")]
    _schema: Option<String>,
}

#[derive(Deserialize)]
#[serde(try_from = "u64")]
struct Version;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
struct Behavior {
    /// Continue after the game has lost its connection to the server
    auto_reconnect: bool,
    /// Pause the game while deploying operators
    deployment_with_pause: Option<bool>,
}

impl Default for Behavior {
    fn default() -> Self {
        Self {
            auto_reconnect: true,
            deployment_with_pause: None,
        }
    }
}

#[derive(Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
struct Advanced {
    /// What runs the text recognition: `cpu` or a GPU such as `webgpu:0`
    #[cfg_attr(test, schemars(length(min = 1)))]
    inference_engine: Option<String>,
    /// Load the resources in the `resource` directory of the configuration
    user_resource: bool,
}

#[derive(Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
struct Reports {
    penguin: Option<RawReport>,
    yituliu: Option<RawReport>,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[cfg_attr(test, schemars(rename = "Report"))]
#[serde(deny_unknown_fields)]
struct RawReport {
    enable: bool,
    /// Your user ID at the service
    id: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum InvalidProfile {
    #[error("unsupported profile version {0}, expected 2")]
    Version(u64),
    #[error("`account` is empty, remove it to stay logged in to the current account")]
    EmptyAccount,
    #[error("client type `{0}` does not support switching accounts, remove `account`")]
    Account(ClientType),
    #[error("client type `{client_type}` does not support reports, disable `report.{service}`")]
    Report {
        client_type: ClientType,
        service: &'static str,
    },
    #[error("`advanced.inference_engine` is empty, expected `cpu` or a GPU such as `webgpu:0`")]
    EmptyInferenceEngine,
}

impl TryFrom<u64> for Version {
    type Error = InvalidProfile;

    fn try_from(version: u64) -> Result<Self, InvalidProfile> {
        match version {
            2 => Ok(Self),
            _ => Err(InvalidProfile::Version(version)),
        }
    }
}

impl TryFrom<RawProfile> for Profile {
    type Error = InvalidProfile;

    fn try_from(raw: RawProfile) -> Result<Self, InvalidProfile> {
        let RawProfile {
            version: Version,
            client_type,
            account,
            connection,
            behavior,
            advanced,
            report,
            _schema: _,
        } = raw;

        if let Some(account) = &account {
            if account.trim().is_empty() {
                return Err(InvalidProfile::EmptyAccount);
            }
            if !can_switch_account(client_type) {
                return Err(InvalidProfile::Account(client_type));
            }
        }

        let enabled = |report: Option<RawReport>, service| match report {
            Some(RawReport { enable: true, id }) => {
                if client_type.server_report().is_none() {
                    return Err(InvalidProfile::Report {
                        client_type,
                        service,
                    });
                }
                Ok(Some(Report { id }))
            }
            _ => Ok(None),
        };

        let ocr = match advanced.inference_engine {
            None => None,
            Some(engine) if engine.is_empty() => return Err(InvalidProfile::EmptyInferenceEngine),
            Some(engine) if engine.eq_ignore_ascii_case("cpu") => Some(OcrDevice::Cpu),
            Some(engine) => Some(OcrDevice::Gpu(engine)),
        };

        Ok(Self {
            context: TaskContext {
                client_type,
                account,
                penguin: enabled(report.penguin, "penguin")?,
                yituliu: enabled(report.yituliu, "yituliu")?,
            },
            connection,
            behavior,
            ocr,
            user_resource: advanced.user_resource,
        })
    }
}

fn can_switch_account(client_type: ClientType) -> bool {
    match client_type {
        ClientType::Official | ClientType::Bilibili | ClientType::Txwy | ClientType::YoStarKR => {
            true
        }
        ClientType::YoStarEN | ClientType::YoStarJP => false,
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::{fs, path::Path};

    use maa_daemon::ConnectionPlan;
    use maa_types::TouchMode;
    use serde_json::json;
    use tempfile::TempDir;

    use super::*;

    const FULL: &str = r#"
        version = 2
        client_type = "Official"
        account = "1234"

        [connection]
        type = "ADB"
        address = "127.0.0.1:5555"
        adb_path = "adb"
        touch_mode = "MaaTouch"
        adb_lite = false
        kill_adb_on_exit = false
        config = "General"

        [behavior]
        auto_reconnect = true
        deployment_with_pause = false

        [advanced]
        inference_engine = "cpu"
        user_resource = false

        [report.penguin]
        enable = true
        id = "12345678"

        [report.yituliu]
        enable = true
        id = "12345678"
    "#;

    fn parse(profile: &str) -> Profile {
        toml::from_str(profile).unwrap()
    }

    fn message(profile: &str) -> String {
        toml::from_str::<Profile>(profile)
            .unwrap_err()
            .message()
            .to_owned()
    }

    fn with_connection(connection: &str) -> Profile {
        parse(&format!("version = 2\nconnection = {connection}"))
    }

    /// Create the given resource directories, relative to the returned root.
    fn installation(resources: &[&str]) -> (TempDir, Installation) {
        let root = tempfile::tempdir().unwrap();
        for resource in resources {
            fs::create_dir_all(root.path().join(resource)).unwrap();
        }
        let installation = Installation {
            profile: "main".to_owned(),
            library: root.path().join("libMaaCore"),
            user_dir: root.path().join("state"),
            resources: vec![
                root.path().join("data/resource"),
                root.path().join("cache/resource"),
            ],
            user_resource: root.path().join("config/resource"),
            locks: vec![root.path().join("lock")],
        };
        (root, installation)
    }

    fn resources(root: &Path, spec: &DeviceSpec) -> Vec<String> {
        spec.core
            .resources
            .iter()
            .map(|dir| {
                let dir = dir.strip_prefix(root).unwrap();
                dir.to_str().unwrap().replace('\\', "/")
            })
            .collect()
    }

    #[test]
    fn all_formats_are_equivalent() {
        let toml = parse(FULL);
        let json = json!({
            "version": 2,
            "client_type": "Official",
            "account": "1234",
            "connection": {
                "type": "ADB",
                "address": "127.0.0.1:5555",
                "adb_path": "adb",
                "touch_mode": "MaaTouch",
                "adb_lite": false,
                "kill_adb_on_exit": false,
                "config": "General",
            },
            "behavior": { "auto_reconnect": true, "deployment_with_pause": false },
            "advanced": { "inference_engine": "cpu", "user_resource": false },
            "report": {
                "penguin": { "enable": true, "id": "12345678" },
                "yituliu": { "enable": true, "id": "12345678" },
            },
        });
        assert_eq!(
            serde_json::from_str::<Profile>(&json.to_string()).unwrap(),
            toml
        );
        assert_eq!(
            yaml_serde::from_str::<Profile>(&yaml_serde::to_string(&json).unwrap()).unwrap(),
            toml
        );
    }

    #[test]
    fn spec_of_a_full_profile() {
        let (root, installation) = installation(&["data/resource"]);
        let spec = parse(FULL).device_spec(&installation).unwrap();
        assert_eq!(spec, DeviceSpec {
            core: CoreSpec {
                library: root.path().join("libMaaCore"),
                user_dir: root.path().join("state"),
                ocr: Some(OcrDevice::Cpu),
                resources: vec![root.path().join("data")],
                locks: vec![root.path().join("lock")],
            },
            instance: InstanceOptions {
                touch_mode: Some(TouchMode::MaaTouch),
                deployment_with_pause: Some(false),
                adb_lite_enabled: Some(false),
                kill_adb_on_exit: Some(false),
                client_type: Some(ClientType::Official),
            },
            connection: ConnectionPlan::Adb {
                adb_path: "adb".to_owned(),
                address: "127.0.0.1:5555".to_owned(),
                config: "General".to_owned(),
            },
            auto_reconnect: true,
            profile: Some("main".to_owned()),
        });
    }

    #[test]
    fn spec_of_a_minimal_profile() {
        let (root, installation) =
            installation(&["data/resource/platform_diff/iOS/resource", "cache/resource"]);
        let profile = with_connection("{ type = 'PlayCover' }");
        let spec = profile.device_spec(&installation).unwrap();

        assert_eq!(resources(root.path(), &spec), [
            "data",
            "cache",
            "data/resource/platform_diff/iOS",
        ]);
        assert_eq!(spec.core.ocr, None);
        assert_eq!(spec.instance, InstanceOptions {
            touch_mode: Some(TouchMode::MacPlayTools),
            client_type: Some(ClientType::Official),
            ..Default::default()
        });
        assert_eq!(spec.connection, ConnectionPlan::PlayCover {
            address: "127.0.0.1:1717".to_owned(),
            config: "CompatMac".to_owned(),
        });
        assert!(spec.auto_reconnect);
        assert_eq!(profile.task_context(), TaskContext::default());
    }

    #[test]
    fn client_and_connection_select_resources() {
        let (root, installation) = installation(&[
            "data/resource/global/YoStarEN/resource",
            "data/resource/global/YoStarJP/resource",
            "data/resource/platform_diff/iOS/resource",
            "cache/resource/global/YoStarEN/resource",
        ]);
        for (client_type, connection, expected) in [
            ("Bilibili", "Waydroid", &["data", "cache"][..]),
            ("YoStarEN", "Waydroid", &[
                "data",
                "cache",
                "data/resource/global/YoStarEN",
                "cache/resource/global/YoStarEN",
            ]),
            ("YoStarJP", "PlayCover", &[
                "data",
                "cache",
                "data/resource/global/YoStarJP",
                "data/resource/platform_diff/iOS",
            ]),
            // Not installed
            ("txwy", "Waydroid", &["data", "cache"]),
        ] {
            let profile = parse(&format!(
                "version = 2\nclient_type = '{client_type}'\nconnection.type = '{connection}'"
            ));
            let spec = profile.device_spec(&installation).unwrap();
            assert_eq!(resources(root.path(), &spec), expected, "{client_type}");
            assert_eq!(spec.instance.client_type, client_type.parse().ok());
        }
    }

    #[test]
    fn select_the_inference_engine() {
        let (_root, installation) = installation(&["data/resource"]);
        for (engine, expected) in [
            ("cpu", OcrDevice::Cpu),
            ("CPU", OcrDevice::Cpu),
            ("webgpu:0", OcrDevice::Gpu("webgpu:0".to_owned())),
        ] {
            let profile = parse(&format!(
                "version = 2\nconnection.type = 'Waydroid'\nadvanced.inference_engine = '{engine}'"
            ));
            let spec = profile.device_spec(&installation).unwrap();
            assert_eq!(spec.core.ocr, Some(expected));
        }
    }

    #[test]
    fn overrides_take_precedence() {
        let (root, installation) = installation(&[
            "data/resource/global/YoStarEN/resource",
            "config/resource/global/YoStarEN/resource",
        ]);
        let mut profile = parse(
            r#"
            version = 2
            client_type = "YoStarEN"
            connection = { type = "ADB", address = "original" }
            "#,
        );

        profile.apply(Overrides::default()).unwrap();
        let spec = profile.device_spec(&installation).unwrap();
        assert!(spec.auto_reconnect);
        assert!(
            matches!(spec.connection, ConnectionPlan::Adb { address, .. } if address == "original")
        );

        profile
            .apply(Overrides {
                address: Some("custom".to_owned()),
                user_resource: true,
                no_auto_reconnect: true,
            })
            .unwrap();
        let spec = profile.device_spec(&installation).unwrap();
        assert!(!spec.auto_reconnect);
        assert_eq!(resources(root.path(), &spec), [
            "data",
            "config",
            "data/resource/global/YoStarEN",
            "config/resource/global/YoStarEN",
        ]);
        assert!(
            matches!(spec.connection, ConnectionPlan::Adb { address, .. } if address == "custom")
        );
    }

    #[test]
    fn overrides_never_undo_the_profile() {
        let (root, installation) = installation(&["data/resource", "config/resource"]);
        let mut profile = parse(
            r#"
            version = 2
            connection.type = "Waydroid"
            behavior.auto_reconnect = false
            advanced.user_resource = true
            "#,
        );
        profile.apply(Overrides::default()).unwrap();
        let spec = profile.device_spec(&installation).unwrap();
        assert!(!spec.auto_reconnect);
        assert_eq!(resources(root.path(), &spec), ["data", "config"]);
    }

    #[test]
    fn waydroid_rejects_an_address_from_the_command_line() {
        let error = with_connection("{ type = 'Waydroid' }")
            .apply(Overrides {
                address: Some("127.0.0.1:5555".to_owned()),
                ..Default::default()
            })
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "cannot use the address `127.0.0.1:5555`: connection type `Waydroid` gets the address \
             from the running session"
        );
    }

    #[test]
    fn resources_are_required() {
        let (_root, installation) = installation(&[]);
        assert!(matches!(
            with_connection("{ type = 'Waydroid' }").device_spec(&installation),
            Err(Error::NoResource)
        ));
    }

    #[test]
    fn lifecycle_decides_how_to_start_and_finish() {
        for (connection, start_env, finish) in [
            ("{ type = 'Waydroid' }", true, Finish::StopEnvIfStarted),
            (
                "{ type = 'Waydroid', lifecycle = 'auto' }",
                true,
                Finish::StopEnvIfStarted,
            ),
            (
                "{ type = 'Waydroid', lifecycle = 'managed' }",
                true,
                Finish::StopEnv,
            ),
            (
                "{ type = 'Waydroid', lifecycle = 'keep' }",
                true,
                Finish::CloseGame,
            ),
            (
                "{ type = 'Waydroid', lifecycle = 'manual' }",
                false,
                Finish::CloseGame,
            ),
            ("{ type = 'ADB' }", true, Finish::CloseGame),
            ("{ type = 'MuMuPro' }", true, Finish::CloseGame),
            ("{ type = 'Androws' }", true, Finish::CloseGame),
            ("{ type = 'PlayCover' }", true, Finish::CloseGame),
        ] {
            let profile = with_connection(connection);
            assert_eq!(profile.start_env(), start_env, "{connection}");
            assert_eq!(profile.finish(true), finish, "{connection}");
            assert_eq!(profile.finish(false), Finish::KeepRunning, "{connection}");
        }
    }

    #[test]
    fn context_for_tasks() {
        assert_eq!(parse(FULL).task_context(), TaskContext {
            client_type: ClientType::Official,
            account: Some("1234".to_owned()),
            penguin: Some(Report {
                id: Some("12345678".to_owned()),
            }),
            yituliu: Some(Report {
                id: Some("12345678".to_owned()),
            }),
        });

        let profile = parse(
            r#"
            version = 2
            client_type = "YoStarKR"
            account = "0123"
            connection.type = "ADB"
            report.penguin.enable = true
            report.yituliu = { enable = false, id = "12345678" }
            "#,
        );
        assert_eq!(profile.task_context(), TaskContext {
            client_type: ClientType::YoStarKR,
            account: Some("0123".to_owned()),
            penguin: Some(Report { id: None }),
            yituliu: None,
        });
    }

    #[test]
    fn reject_accounts_that_cannot_be_used() {
        for client_type in ["YoStarEN", "YoStarJP"] {
            assert_eq!(
                message(&format!(
                    "version = 2\nclient_type = '{client_type}'\naccount = '1234'\n\
                     connection.type = 'ADB'"
                )),
                format!(
                    "client type `{client_type}` does not support switching accounts, remove \
                     `account`"
                )
            );
        }
        for client_type in ["Official", "Bilibili", "txwy", "YoStarKR"] {
            parse(&format!(
                "version = 2\nclient_type = '{client_type}'\naccount = '1234'\n\
                 connection.type = 'ADB'"
            ));
        }
        assert_eq!(
            message("version = 2\naccount = ' '\nconnection.type = 'ADB'"),
            "`account` is empty, remove it to stay logged in to the current account"
        );
    }

    #[test]
    fn reject_reports_of_the_traditional_chinese_client() {
        for service in ["penguin", "yituliu"] {
            let profile = |enable| {
                format!(
                    "version = 2\nclient_type = 'txwy'\nconnection.type = 'ADB'\n\
                     report.{service}.enable = {enable}"
                )
            };
            assert_eq!(
                message(&profile(true)),
                format!("client type `txwy` does not support reports, disable `report.{service}`")
            );
            parse(&profile(false));
        }
    }

    #[test]
    fn reject_malformed_profiles() {
        for (profile, expected) in [
            ("connection.type = 'ADB'", "missing field `version`"),
            (
                "version = 1\nconnection.type = 'ADB'",
                "unsupported profile version 1, expected 2",
            ),
            ("version = 2", "missing field `connection`"),
            (
                "version = 2\ninherits = 'default'\nconnection.type = 'ADB'",
                "unknown field `inherits`, expected one of `version`, `client_type`, `account`, \
                 `connection`, `behavior`, `advanced`, `report`, `$schema`",
            ),
            (
                "version = 2\nconnection.type = 'ADB'\nbehavior.reconnect = true",
                "unknown field `reconnect`, expected `auto_reconnect` or `deployment_with_pause`",
            ),
            (
                "version = 2\nconnection.type = 'ADB'\nadvanced.gpu_ocr = 1",
                "unknown field `gpu_ocr`, expected `inference_engine` or `user_resource`",
            ),
            (
                "version = 2\nconnection.type = 'ADB'\nadvanced.inference_engine = ''",
                "`advanced.inference_engine` is empty, expected `cpu` or a GPU such as `webgpu:0`",
            ),
            (
                "version = 2\nconnection.type = 'ADB'\nreport.penguin.id = '1'",
                "missing field `enable`",
            ),
            (
                "version = 2\nclient_type = 'Global'\nconnection.type = 'ADB'",
                "unknown variant `Global`, expected one of `Official`, `Bilibili`, `txwy`, \
                 `YoStarEN`, `YoStarJP`, `YoStarKR`",
            ),
        ] {
            assert_eq!(message(profile), expected);
        }
    }
}
