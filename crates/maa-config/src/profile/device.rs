use std::{
    env::{
        self,
        consts::{DLL_PREFIX, DLL_SUFFIX, EXE_SUFFIX},
    },
    path::{self, Path, PathBuf},
};

use maa_run_types::{Connection, Env, EnvPlan, StopEnv};
use maa_str_ext::ToUtf8String;
use maa_types::{ClientType, TouchMode};
use serde::Deserialize;
use serde_json::{Map, Value};

use super::{Error, adb};

const MUMU_PRO_ADB: &str =
    "/Applications/MuMuPlayer.app/Contents/MacOS/MuMuEmulator.app/Contents/MacOS/tools/adb";

/// The type of the device, and how to start and connect to it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(
    any(test, feature = "schema"),
    derive(schemars::JsonSchema),
    schemars(rename = "Device")
)]
#[serde(tag = "type")]
pub(super) enum DeviceConfig {
    #[serde(rename = "ADB")]
    Adb(AdbConfig),
    #[serde(rename = "AVD")]
    Avd(AvdConfig),
    MuMu(WindowsEmulatorConfig),
    #[serde(rename = "LDPlayer")]
    LdPlayer(WindowsEmulatorConfig),
    MuMuPro(AdbConfig),
    Androws(AdbConfig),
    Waydroid(WaydroidConfig),
    PlayCover(PlayCoverConfig),
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct AdbConfig {
    /// The serial number or network address of the device.
    address: Option<String>,
    /// The path of the ADB executable.
    adb_path: Option<String>,
    /// How MaaCore touches the screen.
    #[serde(default = "default_touch_mode")]
    #[cfg_attr(
        any(test, feature = "schema"),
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
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct WindowsEmulatorConfig {
    /// The installation directory of MuMu or LDPlayer.
    #[cfg_attr(any(test, feature = "schema"), schemars(length(min = 1)))]
    path: PathBuf,
    /// The instance number in the emulator manager.
    #[serde(default)]
    index: u16,
    /// Who starts and stops this instance.
    #[serde(default)]
    lifecycle: Lifecycle,
    /// Whether MaaCore can use the emulator's screenshot library.
    #[serde(default = "enable_extras")]
    extras: bool,
    /// Whether to use the ADB client of MaaCore.
    #[serde(default)]
    adb_lite: bool,
}

fn enable_extras() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct AvdConfig {
    /// The serial number or network address of the emulator.
    address: Option<String>,
    /// The Android SDK containing platform-tools/adb and emulator/emulator.
    sdk_path: Option<PathBuf>,
    /// The name of the AVD to start and stop. Without it, only connect to a running device.
    #[cfg_attr(any(test, feature = "schema"), schemars(length(min = 1)))]
    avd_name: Option<String>,
    /// Who starts and stops the named AVD.
    lifecycle: Option<Lifecycle>,
    /// Whether the emulator shows a window. The default is `false`.
    window: Option<bool>,
    /// The emulator's `-gpu` option. Defaults to `host` (the graphics card), or `auto` on Linux
    /// if `DISPLAY` is unset or empty in the process that starts the emulator.
    gpu: Option<String>,
    /// Whether to use the ADB client of MaaCore instead of the executable where possible.
    #[serde(default)]
    adb_lite: bool,
    /// Whether to use ModAVDExtras for fast screenshots and input.
    #[serde(default = "enable_extras")]
    extras: bool,
}

impl super::Profile {
    /// Returns whether to download ModAVDExtras if the SDK does not include it.
    pub fn auto_avd_extras(&self) -> bool {
        matches!(&self.device, DeviceConfig::Avd(config) if config.extras)
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct WaydroidConfig {
    /// The path of the ADB executable.
    adb_path: Option<String>,
    /// How MaaCore touches the screen.
    #[serde(default = "default_touch_mode")]
    #[cfg_attr(
        any(test, feature = "schema"),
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
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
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
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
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
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
pub(super) enum ScreencapMode {
    #[default]
    Default,
    #[serde(rename = "BGR")]
    Bgr,
    #[serde(rename = "SCK")]
    Sck,
}

impl DeviceConfig {
    pub(super) fn lifecycle(&self) -> Option<Lifecycle> {
        match self {
            Self::MuMu(config) | Self::LdPlayer(config) => Some(config.lifecycle),
            Self::Waydroid(config) => Some(config.lifecycle),
            Self::Avd(config) if config.avd_name.is_some() => {
                Some(config.lifecycle.unwrap_or_default())
            }
            _ => None,
        }
    }

    pub(super) fn validate(&self) -> Result<(), String> {
        if let Self::MuMu(config) | Self::LdPlayer(config) = self
            && config.path.as_os_str().is_empty()
        {
            return Err("the emulator installation directory cannot be empty".to_owned());
        }
        if let Self::Avd(config) = self {
            match config.avd_name.as_deref() {
                None if config.lifecycle.is_some()
                    || config.window.is_some()
                    || config.gpu.is_some() =>
                {
                    return Err(
                        "`lifecycle`, `window` and `gpu` require `avd_name` in `device`".to_owned(),
                    );
                }
                Some(name) if name.trim().is_empty() => {
                    return Err("`device.avd_name` cannot be empty".to_owned());
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Returns what a run that starts or closes the game does with the environment.
    pub(super) fn env_plan(&self, start_game: bool, close_game: bool) -> EnvPlan {
        let Some(lifecycle) = self.lifecycle().filter(|_| start_game) else {
            return EnvPlan::default();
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
    /// `find_device` gets the path of adb for an `ADB` device or unnamed `AVD` without an address.
    pub(super) fn resolve(
        &self,
        client_type: ClientType,
        find_device: impl FnOnce(&str) -> Result<String, Error>,
    ) -> Result<(Connection, Option<Env>), Error> {
        let or = |value: &Option<String>, default: &str| {
            value.clone().unwrap_or_else(|| default.to_owned())
        };
        let address = |path: &str, address: &Option<String>| match address {
            Some(address) => Ok(address.clone()),
            None => find_device(path),
        };
        let connection = |config: &AdbConfig, adb_path, address, default_config| Connection {
            adb_path,
            address,
            config: or(&config.config, default_config),
            extras: None,
            client_type,
            touch_mode: config.touch_mode,
            adb_lite: config.adb_lite,
        };

        let mut environment = None;
        let connection = match self {
            Self::Adb(config) => {
                let adb_path = or(&config.adb_path, "adb");
                let address = address(&adb_path, &config.address)?;
                connection(config, adb_path, address, config_of_host())
            }
            Self::Avd(config) => {
                let sdk = config.sdk_path.clone().or_else(android_sdk);
                let extras = if config.extras
                    && let Some(sdk) = &sdk
                {
                    let sdk =
                        path::absolute(maa_dirs::expand_tilde(sdk)).map_err(Error::EmulatorRoot)?;
                    match sdk.parent().map(avd_extras).transpose() {
                        Err(Error::MissingAvdLibrary(_)) => None,
                        result => result?,
                    }
                } else {
                    None
                };
                let program = |dir: &str, name: &str| match &sdk {
                    Some(root) => maa_dirs::expand_tilde(root)
                        .join(dir)
                        .join(format!("{name}{EXE_SUFFIX}"))
                        .to_utf8_string()
                        .map_err(Error::AvdPathEncoding),
                    None => Ok(name.to_owned()),
                };
                let adb_path = program("platform-tools", "adb")?;
                let address = if let Some(name) = &config.avd_name {
                    let mut args = Vec::new();
                    if let Some(gpu) = &config.gpu {
                        args.extend(["-gpu".to_owned(), gpu.clone()]);
                    }
                    if config.window != Some(true) {
                        args.push("-no-window".to_owned());
                    }
                    environment = Some(Env::Avd {
                        name: name.clone(),
                        emulator: program("emulator", "emulator")?,
                        args,
                    });
                    or(&config.address, "emulator-5554")
                } else {
                    address(&adb_path, &config.address)?
                };
                Connection {
                    adb_path,
                    address,
                    config: "ModAVD".to_owned(),
                    extras,
                    client_type,
                    touch_mode: TouchMode::ModAvdExtras,
                    adb_lite: config.adb_lite,
                }
            }
            Self::MuMu(options) | Self::LdPlayer(options) => {
                let index = options.index;
                let root = path::absolute(maa_dirs::expand_tilde(&options.path))
                    .map_err(Error::EmulatorRoot)?;
                let mumu = matches!(self, Self::MuMu(_));
                let (bin, config) = if mumu {
                    let bin = if root.join("shell/MuMuManager.exe").is_file() {
                        root.join("shell")
                    } else {
                        root.join("nx_main")
                    };
                    (bin, "MuMuEmulator12")
                } else {
                    (root.clone(), "LDPlayer")
                };
                let program = |name: &str| {
                    bin.join(name)
                        .to_utf8_string()
                        .map_err(Error::EmulatorPathEncoding)
                };
                environment = Some(if mumu {
                    Env::MuMu {
                        manager: program("MuMuManager.exe")?,
                        index,
                    }
                } else {
                    Env::LdPlayer {
                        manager: program("ldconsole.exe")?,
                        index,
                    }
                });
                let extras = if options.extras {
                    let path = root.to_utf8_string().map_err(Error::EmulatorPathEncoding)?;
                    Some(Map::from_iter([
                        ("path".to_owned(), Value::String(path)),
                        ("index".to_owned(), index.into()),
                    ]))
                } else {
                    None
                };
                Connection {
                    adb_path: program("adb.exe")?,
                    address: String::new(),
                    config: config.to_owned(),
                    extras,
                    client_type,
                    touch_mode: TouchMode::MaaTouch,
                    adb_lite: options.adb_lite,
                }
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
            Self::Waydroid(config) => {
                environment = Some(Env::Waydroid);
                Connection {
                    adb_path: or(&config.adb_path, "adb"),
                    // It is only known while Waydroid is running.
                    address: String::new(),
                    config: or(&config.config, "Waydroid"),
                    extras: None,
                    client_type,
                    touch_mode: config.touch_mode,
                    adb_lite: config.adb_lite,
                }
            }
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
                extras: None,
                client_type,
                touch_mode: TouchMode::MacPlayTools,
                adb_lite: false,
            },
        };
        Ok((connection, environment))
    }
}

fn android_sdk() -> Option<PathBuf> {
    if let Some(home) = env::var_os("ANDROID_HOME").filter(|path| !path.is_empty()) {
        return Some(home.into());
    }
    let path = if cfg!(windows) {
        PathBuf::from(env::var_os("LOCALAPPDATA")?).join("Android/Sdk")
    } else if cfg!(target_os = "macos") {
        maa_dirs::expand_tilde(Path::new("~/Library/Android/sdk")).into_owned()
    } else {
        maa_dirs::expand_tilde(Path::new("~/Android/Sdk")).into_owned()
    };
    path.is_dir().then_some(path)
}

/// Returns the connection options for the ModAVDExtras library under `root/extras`.
///
/// # Errors
///
/// Returns an error if the root cannot be resolved as UTF-8 or the library is missing.
pub fn avd_extras(root: &Path) -> Result<Map<String, Value>, Error> {
    let root = path::absolute(maa_dirs::expand_tilde(root)).map_err(Error::EmulatorRoot)?;
    let library = root
        .join("extras")
        .join(format!("{DLL_PREFIX}modavd_extras{DLL_SUFFIX}"));
    if !library.is_file() {
        return Err(Error::MissingAvdLibrary(library));
    }
    let root = root.to_utf8_string().map_err(Error::AvdPathEncoding)?;
    Ok(Map::from_iter([("root".to_owned(), Value::String(root))]))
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
            .0
    }

    fn connection(adb_path: &str, address: &str, config: &str) -> Connection {
        Connection {
            adb_path: adb_path.to_owned(),
            address: address.to_owned(),
            config: config.to_owned(),
            extras: None,
            client_type: ClientType::Bilibili,
            touch_mode: TouchMode::MaaTouch,
            adb_lite: false,
        }
    }

    #[test]
    fn windows_emulators() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let path = root.path();
        for (kind, config, adb) in [
            ("MuMu", "MuMuEmulator12", "nx_main/adb.exe"),
            ("LDPlayer", "LDPlayer", "adb.exe"),
        ] {
            let toml = format!("type = '{kind}'\npath = {path:?}\nindex = 2");
            let device: DeviceConfig = toml::from_str(&toml)?;
            let (conn, env) = device.resolve(ClientType::Official, |_| unreachable!())?;
            assert_eq!(conn.config, config);
            assert_eq!(Path::new(&conn.adb_path), path.join(adb));
            assert!(conn.address.is_empty());
            assert_eq!(
                serde_json::json!(conn.extras),
                serde_json::json!({"path":path,"index":2})
            );
            assert!(matches!(
                env,
                Some(Env::MuMu { index: 2, .. } | Env::LdPlayer { index: 2, .. })
            ));
            assert_eq!(device.env_plan(true, true).stop, StopEnv::IfStarted);
            assert!(!device.env_plan(false, true).start);
            let manual: DeviceConfig =
                toml::from_str(&format!("{toml}\nlifecycle = 'manual'\nextras = false"))?;
            assert!(!manual.env_plan(true, true).start);
            let (conn, _) = manual.resolve(ClientType::Official, |_| unreachable!())?;
            assert!(conn.address.is_empty());
            assert_eq!(conn.extras, None);
        }
        Ok(())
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
    fn find_the_device_without_an_address() -> Result<(), Box<dyn std::error::Error>> {
        let sdk_adb = Path::new("sdk")
            .join("platform-tools")
            .join(format!("adb{EXE_SUFFIX}"))
            .to_utf8_string()?;
        for (device, path, name, touch_mode) in [
            (
                "type = 'ADB'\nadb_path = '/opt/adb'",
                "/opt/adb",
                config_of_host(),
                TouchMode::MaaTouch,
            ),
            (
                "type = 'AVD'\nsdk_path = 'sdk'",
                &sdk_adb,
                "ModAVD",
                TouchMode::ModAvdExtras,
            ),
        ] {
            let config: DeviceConfig = toml::from_str(device)?;
            let (resolved, env) = config.resolve(ClientType::Bilibili, |adb_path| {
                assert_eq!(adb_path, path);
                Ok("emulator-5554".to_owned())
            })?;
            assert_eq!(env, None);
            assert_eq!(resolved, Connection {
                touch_mode,
                ..connection(path, "emulator-5554", name)
            });
        }
        Ok(())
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
        const AVD: &str =
            "`address`, `sdk_path`, `avd_name`, `lifecycle`, `window`, `gpu`, `adb_lite`, `extras`";
        const WAYDROID: &str = "`adb_path`, `touch_mode`, `adb_lite`, `config`, `lifecycle`";
        const PLAY_COVER: &str = "`address` or `screencap_mode`";

        for (device, field, accepted) in [
            ("ADB", "lifecycle = 'auto'", format!("one of {ADB}")),
            ("AVD", "touch_mode = 'ADB'", format!("one of {AVD}")),
            ("AVD", "config = 'General'", format!("one of {AVD}")),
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
