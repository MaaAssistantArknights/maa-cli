//! The device, the game client, the default account and the reports.

mod adb;
mod connection;
mod error;

use std::path::{Path, PathBuf};

use connection::{ConnectionConfig, Lifecycle};
pub use error::Error;
use log::warn;
use maa_executor::{
    AutoReconnect, CoreSpec, DeviceSpec, Env, Finish, OcrDevice, RunOptions, RunPlan, SessionPlan,
};
use maa_types::ClientType;
use serde::Deserialize;

use crate::{Report, TaskContext, version::Version};

/// A profile of config v2.
///
/// Deserializing it rejects unknown fields, and settings that the client does not support.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema), schemars(with = "RawProfile"))]
#[cfg_attr(test, schemars(description = "A profile of maa-cli."))]
#[serde(try_from = "RawProfile")]
pub struct Profile {
    context: TaskContext,
    connection: ConnectionConfig,
    options: RunOptions,
    ocr: Option<OcrDevice>,
    user_resource: bool,
}

/// Options of the command line that take precedence over a profile.
#[derive(Clone, Debug, Default)]
pub struct Overrides {
    /// The address of the device.
    pub address: Option<String>,
    /// Whether to load the resources of the user even if the profile does not ask for it.
    pub user_resource: bool,
    /// The reaction to the game going offline.
    pub auto_reconnect: Option<AutoReconnect>,
}

/// The files of MaaCore and its resources to use.
#[derive(Clone, Debug)]
pub struct Installation {
    /// The path of the MaaCore shared library.
    pub library: PathBuf,
    /// The existing directories named `resource` to load, in this order.
    ///
    /// The one of the user belongs to them if [`Profile::uses_user_resource`] returns `true`.
    /// Resources for other clients and platforms are looked up inside of them.
    pub resources: Vec<PathBuf>,
    /// The files to lock while the library and the resources are in use, see [`CoreSpec::locks`].
    pub locks: Vec<PathBuf>,
}

impl Profile {
    /// Replaces the settings that are given on the command line.
    ///
    /// # Errors
    ///
    /// Returns an error if an address is given for Waydroid, which only has one while it is
    /// running.
    pub fn apply(&mut self, overrides: Overrides) -> Result<(), Error> {
        if let Some(address) = overrides.address {
            self.connection.set_address(address)?;
        }
        self.user_resource |= overrides.user_resource;
        if let Some(auto_reconnect) = overrides.auto_reconnect {
            self.options.auto_reconnect = auto_reconnect;
        }
        Ok(())
    }

    /// Returns the settings that become parameters of tasks.
    pub fn task_context(&self) -> &TaskContext {
        &self.context
    }

    /// Returns whether to load the resources of the user.
    pub fn uses_user_resource(&self) -> bool {
        self.user_resource
    }

    /// Returns the environment of the device, or `None` if the user takes care of it.
    pub fn env(&self) -> Option<Env> {
        self.connection.env()
    }

    /// Returns the settings of a run.
    pub fn run_options(&self) -> RunOptions {
        self.options
    }

    /// Returns the plan to execute the sessions of a task file.
    ///
    /// `start_game` and `close_game` are the settings of the task file.
    pub fn run_plan(
        &self,
        sessions: Vec<SessionPlan>,
        start_game: bool,
        close_game: bool,
    ) -> RunPlan {
        let finish = match self.connection.lifecycle() {
            _ if !close_game => Finish::KeepRunning,
            Some(Lifecycle::Auto) => Finish::StopEnvIfStarted,
            Some(Lifecycle::Managed) => Finish::StopEnv,
            Some(Lifecycle::Keep | Lifecycle::Manual) | None => Finish::CloseGame,
        };
        RunPlan {
            start_env: start_game && self.connection.lifecycle() != Some(Lifecycle::Manual),
            sessions,
            finish,
            options: self.options,
        }
    }

    /// Returns the device with all defaults filled in.
    ///
    /// For an `ADB` connection without an address, this runs `adb devices`.
    ///
    /// # Errors
    ///
    /// Returns an error if the address is missing and there is not exactly one device online.
    pub fn device_spec(&self, installation: Installation) -> Result<DeviceSpec, Error> {
        let client_type = self.context.client_type;
        let connection = self.connection.resolve(client_type, adb::online_device)?;
        let env = self.env();

        let Installation {
            library,
            resources,
            locks,
        } = installation;
        let client = client_type.to_resource();
        let client = client.map(|name| Path::new("global").join(name));
        let platform = (env == Some(Env::PlayCover)).then(|| "platform_diff/iOS".into());
        let mut dirs = resources.clone();
        for path in client.into_iter().chain(platform) {
            let found = maa_dirs::global_path(&resources, path.join("resource"));
            if found.is_empty() {
                warn!("Resource {} not found", path.display());
            }
            dirs.extend(found);
        }

        Ok(DeviceSpec {
            core: CoreSpec {
                library,
                ocr: self.ocr.clone(),
                resources: dirs
                    .iter()
                    .filter_map(|dir| dir.parent())
                    .map(Path::to_owned)
                    .collect(),
                locks,
            },
            connection,
            env,
        })
    }
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct RawProfile {
    #[serde(rename = "version")]
    #[cfg_attr(test, schemars(schema_with = "crate::schema::version"))]
    _version: Version,
    /// The client of the game.
    #[serde(default)]
    #[cfg_attr(test, schemars(schema_with = "crate::schema::client_type"))]
    client_type: ClientType,
    /// The account to log in to if the task file has no sessions.
    #[cfg_attr(test, schemars(length(min = 1)))]
    account: Option<String>,
    connection: ConnectionConfig,
    #[serde(default)]
    behavior: Behavior,
    #[serde(default)]
    advanced: Advanced,
    /// Websites that collect the drops and recruitments of players.
    #[serde(default)]
    report: Reports,
    /// The JSON Schema for editors, which maa-cli ignores.
    #[serde(rename = "$schema")]
    _schema: Option<String>,
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
struct Behavior {
    /// How often to log in again after the game went offline.
    #[serde(with = "AutoReconnectDef")]
    auto_reconnect: AutoReconnect,
    /// Whether to pause the game while deploying operators.
    deployment_with_pause: bool,
}

impl Default for Behavior {
    fn default() -> Self {
        Self {
            auto_reconnect: AutoReconnect::Once,
            deployment_with_pause: false,
        }
    }
}

#[derive(Deserialize)]
#[cfg_attr(test, derive(serde::Serialize, schemars::JsonSchema))]
#[serde(remote = "AutoReconnect", rename_all = "lowercase")]
enum AutoReconnectDef {
    Never,
    Once,
    Always,
}

#[derive(Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
struct Advanced {
    /// What recognizes text: `cpu`, or a GPU such as `webgpu:0`.
    inference_engine: Option<String>,
    /// Whether to load the `resource` directory of the configuration.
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
#[cfg_attr(test, derive(schemars::JsonSchema), schemars(rename = "Report"))]
#[serde(deny_unknown_fields)]
struct RawReport {
    enable: bool,
    /// Your user ID at the website. Reports are anonymous without it.
    id: Option<String>,
}

impl TryFrom<RawProfile> for Profile {
    type Error = String;

    fn try_from(raw: RawProfile) -> Result<Self, String> {
        let client_type = raw.client_type;
        if raw.account.as_deref() == Some("") {
            return Err("`account` cannot be empty".to_owned());
        }
        if raw.account.is_some() && !client_type.can_switch_account() {
            return Err(format!(
                "client type `{client_type}` does not support switching accounts, remove `account`"
            ));
        }

        let enabled = |report: Option<RawReport>, service| match report {
            Some(RawReport { enable: true, id }) if client_type.server_report().is_some() => {
                Ok(Some(Report { id }))
            }
            Some(RawReport { enable: true, .. }) => Err(format!(
                "client type `{client_type}` does not support reports, disable `report.{service}`"
            )),
            _ => Ok(None),
        };
        Ok(Self {
            context: TaskContext {
                client_type,
                account: raw.account,
                penguin: enabled(raw.report.penguin, "penguin")?,
                yituliu: enabled(raw.report.yituliu, "yituliu")?,
            },
            connection: raw.connection,
            options: RunOptions {
                auto_reconnect: raw.behavior.auto_reconnect,
                deployment_with_pause: raw.behavior.deployment_with_pause,
            },
            ocr: raw.advanced.inference_engine.map(|engine| {
                if engine.eq_ignore_ascii_case("cpu") {
                    OcrDevice::Cpu
                } else {
                    OcrDevice::Gpu(engine)
                }
            }),
            user_resource: raw.advanced.user_resource,
        })
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::fs;

    use maa_executor::Connection;
    use maa_types::TouchMode;
    use serde_json::json;
    use tempfile::TempDir;

    use super::*;

    const FULL: &str = r#"
        version = 2
        client_type = "YoStarKR"
        account = "1234"

        [connection]
        type = "ADB"
        address = "127.0.0.1:5555"
        adb_path = "/opt/adb"
        touch_mode = "MiniTouch"
        adb_lite = true
        config = "General"

        [behavior]
        auto_reconnect = "always"
        deployment_with_pause = true

        [advanced]
        inference_engine = "webgpu:0"
        user_resource = true

        [report.penguin]
        enable = true
        id = "12345678"

        [report.yituliu]
        enable = false
        id = "12345678"
    "#;

    fn parse(profile: &str) -> Profile {
        toml::from_str(profile).unwrap()
    }

    fn with_connection(connection: &str) -> Profile {
        parse(&format!("version = 2\nconnection = {connection}"))
    }

    /// Creates resource directories below `data` and `cache`.
    fn installation(subdirs: &[&str]) -> (TempDir, Installation) {
        let root = tempfile::tempdir().unwrap();
        let resources = ["data/resource", "cache/resource"].map(|dir| root.path().join(dir));
        for dir in subdirs {
            fs::create_dir_all(root.path().join(dir)).unwrap();
        }
        let installation = Installation {
            library: root.path().join("libMaaCore"),
            resources: resources.into(),
            locks: vec![root.path().join("lock")],
        };
        (root, installation)
    }

    #[test]
    fn all_formats_are_equivalent() {
        let toml = parse(FULL);
        let json = json!({
            "version": 2,
            "client_type": "YoStarKR",
            "account": "1234",
            "connection": {
                "type": "ADB",
                "address": "127.0.0.1:5555",
                "adb_path": "/opt/adb",
                "touch_mode": "MiniTouch",
                "adb_lite": true,
                "config": "General",
            },
            "behavior": { "auto_reconnect": "always", "deployment_with_pause": true },
            "advanced": { "inference_engine": "webgpu:0", "user_resource": true },
            "report": {
                "penguin": { "enable": true, "id": "12345678" },
                "yituliu": { "enable": false, "id": "12345678" },
            },
        })
        .to_string();
        // JSON is also YAML.
        assert_eq!(serde_json::from_str::<Profile>(&json).unwrap(), toml);
        assert_eq!(yaml_serde::from_str::<Profile>(&json).unwrap(), toml);
    }

    #[test]
    fn full_profile() {
        let (root, installation) = installation(&["cache/resource/global/YoStarKR/resource"]);
        let profile = parse(FULL);
        assert_eq!(profile.task_context(), &TaskContext {
            client_type: ClientType::YoStarKR,
            account: Some("1234".to_owned()),
            penguin: Some(Report {
                id: Some("12345678".to_owned()),
            }),
            yituliu: None,
        });
        assert_eq!(profile.run_options(), RunOptions {
            auto_reconnect: AutoReconnect::Always,
            deployment_with_pause: true,
        });
        assert!(profile.uses_user_resource());
        assert_eq!(profile.device_spec(installation).unwrap(), DeviceSpec {
            core: CoreSpec {
                library: root.path().join("libMaaCore"),
                ocr: Some(OcrDevice::Gpu("webgpu:0".to_owned())),
                resources: ["data", "cache", "cache/resource/global/YoStarKR"]
                    .map(|dir| root.path().join(dir))
                    .into(),
                locks: vec![root.path().join("lock")],
            },
            connection: Connection {
                adb_path: "/opt/adb".to_owned(),
                address: "127.0.0.1:5555".to_owned(),
                config: "General".to_owned(),
                client_type: ClientType::YoStarKR,
                touch_mode: TouchMode::MiniTouch,
                adb_lite: true,
            },
            env: None,
        });
    }

    #[test]
    fn minimal_profile() {
        let (root, installation) = installation(&[
            "data/resource/platform_diff/iOS/resource",
            "data/resource/global/YoStarKR/resource",
        ]);
        let profile = with_connection("{ type = 'PlayCover' }");
        assert_eq!(profile.task_context(), &TaskContext::default());
        assert_eq!(profile.run_options(), RunOptions {
            auto_reconnect: AutoReconnect::Once,
            deployment_with_pause: false,
        });
        assert!(!profile.uses_user_resource());

        let spec = profile.device_spec(installation).unwrap();
        assert_eq!(spec.env, Some(Env::PlayCover));
        assert_eq!(spec.core.ocr, None);
        assert_eq!(
            spec.core.resources,
            ["data", "cache", "data/resource/platform_diff/iOS"].map(|dir| root.path().join(dir))
        );
    }

    #[test]
    fn overrides_take_precedence() {
        let mut profile = with_connection("{ type = 'ADB', address = 'original' }");
        let original = profile.clone();
        profile.apply(Overrides::default()).unwrap();
        assert_eq!(profile, original);

        profile
            .apply(Overrides {
                address: Some("custom".to_owned()),
                user_resource: true,
                auto_reconnect: Some(AutoReconnect::Never),
            })
            .unwrap();
        assert!(profile.uses_user_resource());
        assert_eq!(profile.run_options().auto_reconnect, AutoReconnect::Never);
        let (_root, installation) = installation(&[]);
        let spec = profile.device_spec(installation).unwrap();
        assert_eq!(spec.connection.address, "custom");
    }

    #[test]
    fn waydroid_rejects_an_address_from_the_command_line() {
        let error = with_connection("{ type = 'Waydroid' }")
            .apply(Overrides {
                address: Some("127.0.0.1:5555".to_owned()),
                ..Default::default()
            })
            .unwrap_err();
        assert!(matches!(error, Error::WaydroidAddress(address) if address == "127.0.0.1:5555"));
    }

    #[test]
    fn lifecycle_decides_how_to_start_and_finish() {
        for (connection, start_env, finish) in [
            ("{ type = 'Waydroid' }", true, Finish::StopEnvIfStarted),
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
            ("{ type = 'PlayCover' }", true, Finish::CloseGame),
        ] {
            let profile = with_connection(connection);
            let plan = profile.run_plan(Vec::new(), true, true);
            assert_eq!(plan.start_env, start_env, "{connection}");
            assert_eq!(plan.finish, finish, "{connection}");
            let plan = profile.run_plan(Vec::new(), false, false);
            assert!(!plan.start_env, "{connection}");
            assert_eq!(plan.finish, Finish::KeepRunning, "{connection}");
        }
    }

    #[test]
    fn invalid_profiles() {
        for (profile, expected) in [
            ("connection.type = 'ADB'", "missing field `version`"),
            (
                "version = 1\nconnection.type = 'ADB'",
                "unsupported version 1, expected 2",
            ),
            ("version = 2", "missing field `connection`"),
            (
                "version = 2\ninherits = 'default'\nconnection.type = 'ADB'",
                "unknown field `inherits`, expected one of `version`, `client_type`, `account`, \
                 `connection`, `behavior`, `advanced`, `report`, `$schema`",
            ),
            (
                "version = 2\nconnection.type = 'ADB'\nbehavior.auto_reconnect = 'yes'",
                "unknown variant `yes`, expected one of `never`, `once`, `always`",
            ),
            (
                "version = 2\naccount = ''\nconnection.type = 'ADB'",
                "`account` cannot be empty",
            ),
            (
                "version = 2\nclient_type = 'YoStarEN'\naccount = '1'\nconnection.type = 'ADB'",
                "client type `YoStarEN` does not support switching accounts, remove `account`",
            ),
            (
                "version = 2\nclient_type = 'txwy'\nconnection.type = 'ADB'\n\
                 report.penguin.enable = true",
                "client type `txwy` does not support reports, disable `report.penguin`",
            ),
        ] {
            let error = toml::from_str::<Profile>(profile).unwrap_err();
            assert_eq!(error.message(), expected);
        }
    }
}
