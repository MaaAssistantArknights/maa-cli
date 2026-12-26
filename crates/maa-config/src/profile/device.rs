use maa_executor::{Connection, Env, EnvPlan, StopEnv};
use maa_types::{ClientType, TouchMode};
use serde::Deserialize;

use super::{Error, adb};

const MUMU_PRO_ADB: &str =
    "/Applications/MuMuPlayer.app/Contents/MacOS/MuMuEmulator.app/Contents/MacOS/tools/adb";

/// The type of the device, and how to start and connect to it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema), schemars(rename = "Device"))]
#[serde(tag = "type")]
pub(super) enum DeviceConfig {
    #[serde(rename = "ADB")]
    Adb(AdbConfig),
    MuMuPro(AdbConfig),
    Androws(AdbConfig),
    Waydroid(WaydroidConfig),
    PlayCover(PlayCoverConfig),
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct AdbConfig {
    /// The serial number or network address of the device.
    address: Option<String>,
    /// The path of the ADB executable.
    adb_path: Option<String>,
    /// How MaaCore touches the screen.
    #[serde(default = "default_touch_mode")]
    #[cfg_attr(
        test,
        schemars(
            default = "crate::schema::default_touch_mode",
            schema_with = "crate::schema::touch_mode"
        )
    )]
    touch_mode: TouchMode,
    /// Whether to use the ADB client of MaaCore instead of the executable where possible.
    #[serde(default)]
    adb_lite: bool,
    /// The name of a connection config of MaaCore.
    config: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct WaydroidConfig {
    /// The path of the ADB executable.
    adb_path: Option<String>,
    /// How MaaCore touches the screen.
    #[serde(default = "default_touch_mode")]
    #[cfg_attr(
        test,
        schemars(
            default = "crate::schema::default_touch_mode",
            schema_with = "crate::schema::touch_mode"
        )
    )]
    touch_mode: TouchMode,
    /// Whether to use the ADB client of MaaCore instead of the executable where possible.
    #[serde(default)]
    adb_lite: bool,
    /// The name of a connection config of MaaCore.
    config: Option<String>,
    #[serde(default)]
    lifecycle: Lifecycle,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct PlayCoverConfig {
    /// The address of PlayTools.
    address: Option<String>,
    #[serde(default)]
    screencap_mode: ScreencapMode,
}

fn default_touch_mode() -> TouchMode {
    TouchMode::MaaTouch
}

/// Who starts and stops the environment that the game runs in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub(super) enum Lifecycle {
    /// Start it, and stop it only if this run has started it.
    #[default]
    Auto,
    /// Start it and keep it running.
    Keep,
    /// Leave both to the user.
    Manual,
}

/// The method that PlayCover uses to take screenshots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub(super) enum ScreencapMode {
    #[default]
    Default,
    #[serde(rename = "BGR")]
    Bgr,
    #[serde(rename = "SCK")]
    Sck,
}

impl DeviceConfig {
    pub(super) fn set_address(&mut self, new: String) -> Result<(), Error> {
        match self {
            Self::Adb(AdbConfig { address, .. })
            | Self::MuMuPro(AdbConfig { address, .. })
            | Self::Androws(AdbConfig { address, .. })
            | Self::PlayCover(PlayCoverConfig { address, .. }) => {
                *address = Some(new);
                Ok(())
            }
            Self::Waydroid(_) => Err(Error::WaydroidAddress(new)),
        }
    }

    pub(super) fn environment(&self) -> Option<Env> {
        match self {
            Self::Adb(_) | Self::MuMuPro(_) | Self::Androws(_) | Self::PlayCover(_) => None,
            Self::Waydroid(_) => Some(Env::Waydroid),
        }
    }

    /// Returns what a run that starts or closes the game does with the environment.
    pub(super) fn env_plan(&self, start_game: bool, close_game: bool) -> EnvPlan {
        let lifecycle = match self {
            Self::Waydroid(config) if start_game => config.lifecycle,
            // Without starting anything, there is nothing to stop either.
            _ => return EnvPlan::default(),
        };
        EnvPlan {
            start: lifecycle != Lifecycle::Manual,
            stop: if lifecycle == Lifecycle::Auto && close_game {
                StopEnv::IfStarted
            } else {
                StopEnv::Never
            },
        }
    }

    /// Fills in all defaults.
    ///
    /// `find_device` gets the path of adb. It is only called for an `ADB` device without an
    /// address.
    pub(super) fn resolve(
        &self,
        client_type: ClientType,
        find_device: impl FnOnce(&str) -> Result<String, Error>,
    ) -> Result<Connection, Error> {
        let or = |value: &Option<String>, default: &str| {
            value.clone().unwrap_or_else(|| default.to_owned())
        };
        let connection = |config: &AdbConfig, adb_path, address, default_config| Connection {
            adb_path,
            address,
            config: or(&config.config, default_config),
            client_type,
            touch_mode: config.touch_mode,
            adb_lite: config.adb_lite,
        };

        Ok(match self {
            Self::Adb(config) => {
                let adb_path = or(&config.adb_path, "adb");
                let address = match &config.address {
                    Some(address) => address.clone(),
                    None => find_device(&adb_path)?,
                };
                connection(config, adb_path, address, config_of_host())
            }
            Self::MuMuPro(config) => connection(
                config,
                or(&config.adb_path, MUMU_PRO_ADB),
                or(&config.address, "127.0.0.1:16384"),
                config_of_host(),
            ),
            Self::Androws(config) => connection(
                config,
                config
                    .adb_path
                    .clone()
                    .unwrap_or_else(adb::androws_adb_path),
                or(&config.address, "127.0.0.1:5555"),
                "Androws",
            ),
            Self::Waydroid(config) => Connection {
                adb_path: or(&config.adb_path, "adb"),
                // It is only known while Waydroid is running.
                address: String::new(),
                config: or(&config.config, "Waydroid"),
                client_type,
                touch_mode: config.touch_mode,
                adb_lite: config.adb_lite,
            },
            Self::PlayCover(config) => Connection {
                adb_path: String::new(),
                address: or(&config.address, "127.0.0.1:1717"),
                // MaaCore takes the screenshot method from the name of the config. Any other name
                // selects the default.
                config: match config.screencap_mode {
                    ScreencapMode::Default => "CompatMac",
                    ScreencapMode::Bgr => "MacBGR",
                    ScreencapMode::Sck => "MacSCK",
                }
                .to_owned(),
                client_type,
                touch_mode: TouchMode::MacPlayTools,
                adb_lite: false,
            },
        })
    }
}

fn config_of_host() -> &'static str {
    if cfg!(target_os = "macos") {
        "CompatMac"
    } else if cfg!(target_os = "linux") {
        "CompatPOSIXShell"
    } else {
        "General"
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn resolve(connection: &str) -> Connection {
        let config: DeviceConfig = toml::from_str(connection).unwrap();
        config
            .resolve(ClientType::Bilibili, |adb_path| {
                panic!("must not look for devices with {adb_path}")
            })
            .unwrap()
    }

    fn connection(adb_path: &str, address: &str, config: &str) -> Connection {
        Connection {
            adb_path: adb_path.to_owned(),
            address: address.to_owned(),
            config: config.to_owned(),
            client_type: ClientType::Bilibili,
            touch_mode: TouchMode::MaaTouch,
            adb_lite: false,
        }
    }

    #[test]
    fn defaults() {
        assert_eq!(
            resolve("type = 'ADB'\naddress = 'device'"),
            connection("adb", "device", config_of_host())
        );
        assert_eq!(
            resolve("type = 'MuMuPro'"),
            connection(MUMU_PRO_ADB, "127.0.0.1:16384", config_of_host())
        );
        assert_eq!(
            resolve("type = 'Androws'"),
            connection(&adb::androws_adb_path(), "127.0.0.1:5555", "Androws")
        );
        assert_eq!(
            resolve("type = 'Waydroid'"),
            connection("adb", "", "Waydroid")
        );
        assert_eq!(resolve("type = 'PlayCover'"), Connection {
            touch_mode: TouchMode::MacPlayTools,
            ..connection("", "127.0.0.1:1717", "CompatMac")
        });
    }

    #[test]
    fn explicit_settings() {
        const OPTIONS: &str = r#"
            adb_path = "/opt/adb"
            touch_mode = "MiniTouch"
            adb_lite = true
            config = "Custom"
        "#;
        let expected = Connection {
            touch_mode: TouchMode::MiniTouch,
            adb_lite: true,
            ..connection("/opt/adb", "device", "Custom")
        };
        for name in ["ADB", "MuMuPro", "Androws"] {
            let config = format!("type = '{name}'\naddress = 'device'\n{OPTIONS}");
            assert_eq!(resolve(&config), expected);
        }
        assert_eq!(
            resolve(&format!("type = 'Waydroid'\n{OPTIONS}")),
            Connection {
                address: String::new(),
                ..expected
            }
        );
    }

    #[test]
    fn find_the_device_without_an_address() {
        let config: DeviceConfig = toml::from_str("type = 'ADB'\nadb_path = '/opt/adb'").unwrap();
        let resolved = config.resolve(ClientType::Bilibili, |adb_path| {
            assert_eq!(adb_path, "/opt/adb");
            Ok("emulator-5554".to_owned())
        });
        assert_eq!(
            resolved.unwrap(),
            connection("/opt/adb", "emulator-5554", config_of_host())
        );
    }

    #[test]
    fn screencap_modes_of_playcover() {
        for (mode, config) in [
            ("Default", "CompatMac"),
            ("BGR", "MacBGR"),
            ("SCK", "MacSCK"),
        ] {
            let connection = resolve(&format!(
                "type = 'PlayCover'\naddress = 'localhost:1717'\nscreencap_mode = '{mode}'"
            ));
            assert_eq!(connection.address, "localhost:1717");
            assert_eq!(connection.config, config);
        }
    }

    #[test]
    fn reject_fields_of_other_device_types() {
        const ADB: &str = "`address`, `adb_path`, `touch_mode`, `adb_lite`, `config`";
        const WAYDROID: &str = "`adb_path`, `touch_mode`, `adb_lite`, `config`, `lifecycle`";
        const PLAY_COVER: &str = "`address` or `screencap_mode`";

        for (device, field, accepted) in [
            ("ADB", "lifecycle = 'auto'", format!("one of {ADB}")),
            (
                "MuMuPro",
                "kill_adb_on_exit = true",
                format!("one of {ADB}"),
            ),
            ("Androws", "screencap_mode = 'SCK'", format!("one of {ADB}")),
            ("Waydroid", "address = 'x'", format!("one of {WAYDROID}")),
            ("PlayCover", "adb_path = 'adb'", PLAY_COVER.to_owned()),
        ] {
            let name = field.split_once(' ').unwrap().0;
            let error =
                toml::from_str::<DeviceConfig>(&format!("type = '{device}'\n{field}")).unwrap_err();
            assert_eq!(
                error.message(),
                format!("unknown field `{name}`, expected {accepted}")
            );
        }
    }
}
