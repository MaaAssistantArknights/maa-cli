//! The device, the game client, the default account and the reports.

mod adb;
mod controller;
mod device;
mod error;

use std::path::{Path, PathBuf};

use device::DeviceConfig;
pub use error::Error;
use log::warn;
use maa_run_types::{
    AutoReconnect, Behavior, CoreSpec, DeviceSpec, OcrDevice, RunPlan, SessionPlan,
};
use maa_types::ClientType;
use serde::Deserialize;

use crate::{Report, TaskContext, version::Version};

/// A profile of config v2.
///
/// Deserializing it rejects unknown fields, and settings that the client does not support.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(
    any(test, feature = "schema"),
    derive(schemars::JsonSchema),
    schemars(with = "RawProfile")
)]
#[cfg_attr(
    any(test, feature = "schema"),
    schemars(description = "A profile of maa-cli.")
)]
#[serde(try_from = "RawProfile")]
pub struct Profile {
    context: TaskContext,
    device: DeviceConfig,
    behavior: Behavior,
    ocr: Option<OcrDevice>,
    user_resource: bool,
}

/// Options of the command line that take precedence over a profile.
#[derive(Clone, Debug, Default)]
pub struct Overrides {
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
    pub fn apply(&mut self, overrides: Overrides) {
        self.user_resource |= overrides.user_resource;
        if let Some(auto_reconnect) = overrides.auto_reconnect {
            self.behavior.auto_reconnect = auto_reconnect;
        }
    }

    /// Returns the settings that become parameters of tasks.
    pub fn task_context(&self) -> &TaskContext {
        &self.context
    }

    /// Returns whether to load the resources of the user.
    pub fn uses_user_resource(&self) -> bool {
        self.user_resource
    }

    /// Returns whether a run can start and stop the environment.
    pub fn has_environment(&self) -> bool {
        self.device.lifecycle().is_some()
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
        RunPlan {
            sessions,
            close_game,
            environment: self.device.env_plan(start_game, close_game),
            behavior: self.behavior,
        }
    }

    /// Returns the device with absolute program paths and all defaults filled in.
    ///
    /// This runs `adb devices` for a generic ADB device or unnamed `AVD` without an address.
    ///
    /// # Errors
    ///
    /// Returns an error if a program or device cannot be found or a path is not UTF-8.
    pub fn device_spec(&self, installation: Installation) -> Result<DeviceSpec, Error> {
        let client_type = self.context.client_type;
        let device = self.device.resolve(adb::online_device)?;

        let Installation {
            library,
            resources,
            locks,
        } = installation;
        let client = client_type.to_resource();
        let client = client.map(|name| Path::new("global").join(name));
        let platform = match self.device {
            DeviceConfig::PlayCover { .. } => Some("platform_diff/iOS".into()),
            DeviceConfig::Win32 { .. } => Some("platform_diff/PC".into()),
            _ => None,
        };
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
            client_type,
            device,
        })
    }
}

#[derive(Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct RawProfile {
    #[serde(rename = "version")]
    #[cfg_attr(
        any(test, feature = "schema"),
        schemars(schema_with = "crate::schema::version")
    )]
    _version: Version,
    /// The client of the game.
    #[serde(default)]
    #[cfg_attr(
        any(test, feature = "schema"),
        schemars(schema_with = "crate::schema::client_type")
    )]
    client_type: ClientType,
    /// The account to log in to if the task file has no sessions.
    #[cfg_attr(any(test, feature = "schema"), schemars(length(min = 1)))]
    account: Option<String>,
    device: DeviceConfig,
    #[serde(default)]
    behavior: RawBehavior,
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
#[cfg_attr(
    any(test, feature = "schema"),
    derive(schemars::JsonSchema),
    schemars(rename = "Behavior")
)]
#[serde(default, deny_unknown_fields)]
struct RawBehavior {
    /// How often to log in again after the game went offline.
    #[serde(with = "AutoReconnectDef")]
    auto_reconnect: AutoReconnect,
    /// Whether to pause the game while deploying operators.
    deployment_with_pause: bool,
}

impl Default for RawBehavior {
    fn default() -> Self {
        Self {
            auto_reconnect: AutoReconnect::Once,
            deployment_with_pause: false,
        }
    }
}

#[derive(Deserialize)]
#[cfg_attr(
    any(test, feature = "schema"),
    derive(serde::Serialize, schemars::JsonSchema)
)]
#[serde(remote = "AutoReconnect", rename_all = "lowercase")]
enum AutoReconnectDef {
    Never,
    Once,
    Always,
}

#[derive(Default, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
struct Advanced {
    /// What recognizes text: `cpu`, or a GPU such as `webgpu:0`.
    inference_engine: Option<String>,
    /// Whether to load the `resource` directory of the configuration.
    user_resource: bool,
}

#[derive(Default, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
struct Reports {
    penguin: Option<RawReport>,
    yituliu: Option<RawReport>,
}

#[derive(Deserialize)]
#[cfg_attr(
    any(test, feature = "schema"),
    derive(schemars::JsonSchema),
    schemars(rename = "Report")
)]
#[serde(deny_unknown_fields)]
struct RawReport {
    enable: bool,
    /// Your user ID at the website. Reports are anonymous without it.
    id: Option<String>,
}

impl TryFrom<RawProfile> for Profile {
    type Error = String;

    fn try_from(raw: RawProfile) -> Result<Self, String> {
        raw.device.validate()?;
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
            device: raw.device,
            behavior: Behavior {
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

    use maa_run_types::{
        Adb, AdbConnection, AdbTouchMode, AvdController, AvdLaunch, DeviceKind, EnvPlan, StopEnv,
    };
    use serde_json::json;
    use tempfile::TempDir;

    use super::*;

    const FULL: &str = r#"
        version = 2
        client_type = "YoStarKR"
        account = "1234"

        [device]
        type = "Generic"
        address = "127.0.0.1:5555"
        adb_path = "/opt/adb"
        [device.controller]
        type = "ADB"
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

    fn with_device(device: &str) -> Profile {
        parse(&format!("version = 2\ndevice = {device}"))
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
            "device": {
                "type": "Generic",
                "address": "127.0.0.1:5555",
                "adb_path": "/opt/adb",
                "controller": {
                    "type": "ADB",
                    "touch_mode": "MiniTouch",
                    "adb_lite": true,
                    "config": "General",
                },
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
        assert_eq!(profile.behavior, Behavior {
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
            client_type: ClientType::YoStarKR,
            device: DeviceKind::Generic(Adb {
                adb: AdbConnection {
                    adb_path: adb::program("/opt/adb", "device.adb_path").unwrap(),
                    address: "127.0.0.1:5555".to_owned(),
                    adb_lite: true,
                },
                config: "General".to_owned(),
                touch_mode: AdbTouchMode::MiniTouch,
            }),
        });
    }

    #[test]
    fn avd_with_extras() -> Result<(), Box<dyn std::error::Error>> {
        use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};

        let (root, installation) = installation(&["sdk", "extras"]);
        let sdk = root.path().join("sdk");
        let device = format!("type = 'AVD', address = 'emulator-5554', sdk_path = {sdk:?}");
        let controller = |options: &str| {
            let profile = with_device(&format!("{{ {device} {options} }}"));
            let DeviceKind::Avd { controller, .. } =
                profile.device_spec(installation.clone()).unwrap().device
            else {
                panic!("expected AVD");
            };
            controller
        };
        assert_eq!(controller(""), AvdController::ModAvd { root: None });
        fs::write(
            root.path()
                .join(format!("extras/{DLL_PREFIX}modavd_extras{DLL_SUFFIX}")),
            [],
        )?;
        assert_eq!(controller(""), AvdController::ModAvd {
            root: Some(root.path().display().to_string())
        });
        assert_eq!(
            controller(", controller = { type = 'ADB' }"),
            AvdController::Adb {
                touch_mode: AdbTouchMode::MaaTouch
            }
        );
        Ok(())
    }

    #[test]
    fn arguments_of_the_emulator() {
        for (options, expected) in [
            ("", &["-no-window"][..]),
            ("window = false, gpu = 'auto'", &[
                "-gpu",
                "auto",
                "-no-window",
            ]),
            ("window = true", &[]),
        ] {
            let profile = with_device(&format!(
                "{{ type = 'AVD', avd_name = 'demo', sdk_path = 'sdk', {options} }}"
            ));
            let (_root, installation) = installation(&[]);
            let spec = profile.device_spec(installation).unwrap();
            assert!(
                matches!(spec.device, DeviceKind::Avd { launch: Some(AvdLaunch { args, .. }), .. } if args == expected)
            );
        }
    }

    #[test]
    fn named_avd() -> Result<(), Error> {
        let profile = with_device("{ type = 'AVD', avd_name = 'demo', sdk_path = '~/sdk' }");
        let (_root, installation) = installation(&[]);
        let spec = profile.device_spec(installation)?;
        assert!(profile.has_environment());
        let DeviceKind::Avd { adb, launch, .. } = spec.device else {
            panic!("expected AVD")
        };
        assert_eq!(adb.address, "emulator-5554");
        let sdk = maa_dirs::expand_tilde(Path::new("~/sdk"));
        let exe = std::env::consts::EXE_SUFFIX;
        assert_eq!(
            Path::new(&adb.adb_path),
            sdk.join(format!("platform-tools/adb{exe}"))
        );
        assert_eq!(
            launch,
            Some(AvdLaunch {
                name: "demo".to_owned(),
                emulator: sdk
                    .join("emulator")
                    .join(format!("emulator{exe}"))
                    .display()
                    .to_string(),
                args: vec!["-no-window".to_owned()],
            })
        );
        Ok(())
    }

    #[test]
    fn win32_profile() {
        let (root, installation) = installation(&["data/resource/platform_diff/PC/resource"]);
        let profile = with_device("{ type = 'Win32' }");
        assert!(!profile.has_environment());
        let spec = profile.device_spec(installation).unwrap();
        assert!(matches!(spec.device, DeviceKind::Win32 {
            path: None,
            window_name: None,
            ..
        }));
        assert_eq!(
            spec.core.resources.last(),
            Some(&root.path().join("data/resource/platform_diff/PC"))
        );
    }

    #[test]
    fn minimal_profile() {
        let (root, installation) = installation(&[
            "data/resource/platform_diff/iOS/resource",
            "data/resource/global/YoStarKR/resource",
        ]);
        let profile = with_device("{ type = 'PlayCover' }");
        assert_eq!(profile.task_context(), &TaskContext::default());
        assert_eq!(profile.behavior, Behavior {
            auto_reconnect: AutoReconnect::Once,
            deployment_with_pause: false,
        });
        assert!(!profile.uses_user_resource());

        let spec = profile.device_spec(installation).unwrap();
        assert!(matches!(spec.device, DeviceKind::PlayCover(_)));
        assert_eq!(spec.core.ocr, None);
        assert_eq!(
            spec.core.resources,
            ["data", "cache", "data/resource/platform_diff/iOS"].map(|dir| root.path().join(dir))
        );
    }

    #[test]
    fn overrides_take_precedence() {
        let mut profile =
            with_device("{ type = 'Generic', adb_path = 'cargo', address = 'original' }");
        let original = profile.clone();
        profile.apply(Overrides::default());
        assert_eq!(profile, original);

        profile.apply(Overrides {
            user_resource: true,
            auto_reconnect: Some(AutoReconnect::Never),
        });
        assert!(profile.uses_user_resource());
        assert_eq!(profile.behavior.auto_reconnect, AutoReconnect::Never);
        let (_root, installation) = installation(&[]);
        let spec = profile.device_spec(installation).unwrap();
        assert!(
            matches!(spec.device, DeviceKind::Generic(Adb { adb, .. }) if adb.address == "original")
        );
    }

    #[test]
    fn plan_for_the_environment() {
        let environment = |device, start_game, close_game| {
            let profile = with_device(device);
            let plan = profile.run_plan(Vec::new(), start_game, close_game);
            assert_eq!(plan.close_game, close_game);
            plan.environment
        };
        for (device, start, stop) in [
            ("{ type = 'Waydroid' }", true, StopEnv::IfStarted),
            ("{ type = 'AVD' }", false, StopEnv::Never),
            (
                "{ type = 'AVD', avd_name = 'demo' }",
                true,
                StopEnv::IfStarted,
            ),
            (
                "{ type = 'AVD', avd_name = 'demo', lifecycle = 'manual' }",
                false,
                StopEnv::Never,
            ),
            (
                "{ type = 'AVD', avd_name = 'demo', lifecycle = 'keep' }",
                true,
                StopEnv::Never,
            ),
            (
                "{ type = 'Waydroid', lifecycle = 'keep' }",
                true,
                StopEnv::Never,
            ),
            (
                "{ type = 'Waydroid', lifecycle = 'manual' }",
                false,
                StopEnv::Never,
            ),
            ("{ type = 'Generic' }", false, StopEnv::Never),
            ("{ type = 'PlayCover' }", false, StopEnv::Never),
        ] {
            assert_eq!(environment(device, true, true), EnvPlan { start, stop });
            let stop = StopEnv::Never;
            assert_eq!(environment(device, true, false), EnvPlan { start, stop });
            for close_game in [true, false] {
                let plan = environment(device, false, close_game);
                assert_eq!(plan, EnvPlan::default(), "{device}");
            }
        }
    }

    #[test]
    fn invalid_profiles() {
        for (profile, expected) in [
            ("device.type = 'Generic'", "missing field `version`"),
            (
                "version = 1\ndevice.type = 'Generic'",
                "unsupported version 1, expected 2",
            ),
            ("version = 2", "missing field `device`"),
            (
                "version = 2\ninherits = 'default'\ndevice.type = 'Generic'",
                "unknown field `inherits`, expected one of `version`, `client_type`, `account`, \
                 `device`, `behavior`, `advanced`, `report`, `$schema`",
            ),
            (
                "version = 2\ndevice.type = 'Generic'\nbehavior.auto_reconnect = 'yes'",
                "unknown variant `yes`, expected one of `never`, `once`, `always`",
            ),
            (
                "version = 2\naccount = ''\ndevice.type = 'Generic'",
                "`account` cannot be empty",
            ),
            (
                "version = 2\nclient_type = 'YoStarEN'\naccount = '1'\ndevice.type = 'Generic'",
                "client type `YoStarEN` does not support switching accounts, remove `account`",
            ),
            (
                "version = 2\nclient_type = 'txwy'\ndevice.type = 'Generic'\n\
                 report.penguin.enable = true",
                "client type `txwy` does not support reports, disable `report.penguin`",
            ),
        ] {
            let error = toml::from_str::<Profile>(profile).unwrap_err();
            assert_eq!(error.message(), expected);
        }
    }
}
