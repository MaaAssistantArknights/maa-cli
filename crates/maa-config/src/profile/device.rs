use std::{
    env::{
        self,
        consts::{DLL_PREFIX, DLL_SUFFIX, EXE_SUFFIX},
    },
    path::{self, Path, PathBuf},
};

use maa_run_types::{
    Adb, AdbConnection, AvdController, AvdLaunch, DeviceKind, EnvPlan, LdPlayerController,
    MuMuController, PlayTools, StopEnv, WindowsInstance,
};
use maa_str_ext::ToUtf8String;
use serde::Deserialize;

use super::{Error, adb, controller as ctrl};

const MUMU_PRO_ADB: &str =
    "/Applications/MuMuPlayer.app/Contents/MacOS/MuMuEmulator.app/Contents/MacOS/tools/adb";

/// The type of the device, and how to start and connect to it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(
    any(test, feature = "schema"),
    derive(schemars::JsonSchema),
    schemars(rename = "Device")
)]
#[serde(tag = "type", deny_unknown_fields)]
pub(super) enum DeviceConfig {
    Generic(AdbDevice),
    #[serde(rename = "AVD")]
    Avd(AvdDevice),
    MuMu(WindowsEmulatorConfig<ctrl::MuMuConfig>),
    #[serde(rename = "LDPlayer")]
    LdPlayer(WindowsEmulatorConfig<ctrl::LdPlayerConfig>),
    MuMuPro(AdbDevice),
    Androws(AdbDevice),
    Waydroid {
        /// The path of the adb executable.
        adb_path: Option<String>,
        #[serde(default)]
        lifecycle: Lifecycle,
        #[serde(default)]
        controller: ctrl::AdbOnly,
    },
    Win32 {
        /// Absolute path to the PC game executable. Omit to attach only.
        path: Option<String>,
        /// Exact visible window title, if needed to disambiguate.
        window_name: Option<String>,
        #[serde(default)]
        controller: ctrl::Win32Config,
    },
    PlayCover {
        /// The address of `PlayTools` in the game.
        address: Option<String>,
        #[serde(default)]
        controller: ctrl::PlayCoverConfig,
    },
}

/// A device that is only known by its ADB address.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct AdbDevice {
    /// The serial number or network address. `Generic` detects a single online device.
    address: Option<String>,
    /// The path of the adb executable.
    adb_path: Option<String>,
    #[serde(default)]
    controller: ctrl::AdbOnly,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct WindowsEmulatorConfig<C: Default> {
    /// The installation directory of the emulator. By default, it is read from the registry.
    #[cfg_attr(any(test, feature = "schema"), schemars(length(min = 1)))]
    path: Option<PathBuf>,
    /// The instance number in the emulator manager.
    #[serde(default)]
    index: u16,
    #[serde(default)]
    lifecycle: Lifecycle,
    #[serde(default)]
    controller: C,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct AvdDevice {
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
    #[serde(default)]
    controller: ctrl::AvdConfig,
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

impl DeviceConfig {
    pub(super) fn lifecycle(&self) -> Option<Lifecycle> {
        match self {
            Self::MuMu(config) => Some(config.lifecycle),
            Self::LdPlayer(config) => Some(config.lifecycle),
            Self::Waydroid { lifecycle, .. } => Some(*lifecycle),
            Self::Avd(config) if config.avd_name.is_some() => {
                Some(config.lifecycle.unwrap_or_default())
            }
            _ => None,
        }
    }

    pub(super) fn validate(&self) -> Result<(), String> {
        if let Self::MuMu(WindowsEmulatorConfig {
            path: Some(path), ..
        })
        | Self::LdPlayer(WindowsEmulatorConfig {
            path: Some(path), ..
        }) = self
            && path.as_os_str().is_empty()
        {
            return Err("the emulator installation directory cannot be empty".to_owned());
        }
        if let Self::Win32 {
            path, window_name, ..
        } = self
            && [path, window_name]
                .into_iter()
                .flatten()
                .any(|s| s.trim().is_empty() || s.contains('\0'))
        {
            return Err("Win32 path and window_name must not be empty or contain NUL".into());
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

    /// Resolve preset defaults on the submitting host. Dynamic targets stay with the executor.
    pub(super) fn resolve(
        &self,
        find_device: impl FnOnce(&str) -> Result<String, Error>,
    ) -> Result<DeviceKind, Error> {
        Ok(match self {
            Self::Win32 {
                path,
                window_name,
                controller: ctrl::Win32Config::Win32(methods),
            } => DeviceKind::Win32 {
                path: path.clone(),
                window_name: window_name.clone(),
                controller: *methods,
            },
            Self::Generic(device) => {
                device.resolve(|| "adb".into(), config_of_host(), find_device)?
            }
            Self::MuMuPro(device) => device.resolve(
                || MUMU_PRO_ADB.into(),
                config_of_host(),
                |_| Ok("127.0.0.1:16384".into()),
            )?,
            Self::Androws(device) => device.resolve(adb::androws_adb_path, "Androws", |_| {
                Ok("127.0.0.1:5555".into())
            })?,
            Self::Avd(config) => config.resolve(find_device)?,
            Self::MuMu(config) => {
                let (controller, adb_lite) = match config.controller {
                    ctrl::MuMuConfig::MuMu {
                        touch_mode,
                        adb_lite,
                    } => (MuMuController::MuMu { touch_mode }, adb_lite),
                    ctrl::MuMuConfig::Adb {
                        touch_mode,
                        adb_lite,
                    } => (MuMuController::Adb { touch_mode }, adb_lite),
                };
                DeviceKind::MuMu {
                    instance: config.instance(true, adb_lite)?,
                    controller,
                }
            }
            Self::LdPlayer(config) => {
                let (controller, options) = match &config.controller {
                    ctrl::LdPlayerConfig::LdPlayer(options) => (
                        LdPlayerController::LdPlayer {
                            touch_mode: options.touch_mode,
                        },
                        options,
                    ),
                    ctrl::LdPlayerConfig::Adb(options) => (
                        LdPlayerController::Adb {
                            touch_mode: options.touch_mode,
                        },
                        options,
                    ),
                };
                if options.touch_mode == maa_run_types::AdbTouchMode::MaaTouch {
                    log::warn!(
                        "MaaTouch can cause slow swipes on LDPlayer, consider using MiniTouch"
                    );
                }
                DeviceKind::LdPlayer {
                    instance: config.instance(false, options.adb_lite)?,
                    controller,
                }
            }
            Self::Waydroid {
                adb_path,
                controller: ctrl::AdbOnly::Adb(options),
                ..
            } => DeviceKind::Waydroid {
                adb_path: adb::program(adb_path.as_deref().unwrap_or("adb"), "device.adb_path")?,
                adb_lite: options.adb_lite,
                config: options.config.clone().unwrap_or_else(|| "Waydroid".into()),
                touch_mode: options.touch_mode,
            },
            Self::PlayCover {
                address,
                controller: ctrl::PlayCoverConfig::PlayTools { screencap_mode },
            } => DeviceKind::PlayCover(PlayTools {
                address: address.clone().unwrap_or_else(|| "127.0.0.1:1717".into()),
                screencap_mode: *screencap_mode,
            }),
        })
    }
}

impl AdbDevice {
    fn resolve(
        &self,
        default_adb: impl FnOnce() -> String,
        default_config: &str,
        find_device: impl FnOnce(&str) -> Result<String, Error>,
    ) -> Result<DeviceKind, Error> {
        let ctrl::AdbOnly::Adb(options) = &self.controller;
        let adb_path = adb::program(
            &self.adb_path.clone().unwrap_or_else(default_adb),
            "device.adb_path",
        )?;
        let address = match &self.address {
            Some(address) => address.clone(),
            None => find_device(&adb_path)?,
        };
        Ok(DeviceKind::Generic(Adb {
            adb: AdbConnection {
                adb_path,
                address,
                adb_lite: options.adb_lite,
            },
            config: options
                .config
                .clone()
                .unwrap_or_else(|| default_config.to_owned()),
            touch_mode: options.touch_mode,
        }))
    }
}

impl AvdDevice {
    fn resolve(
        &self,
        find_device: impl FnOnce(&str) -> Result<String, Error>,
    ) -> Result<DeviceKind, Error> {
        let sdk = self
            .sdk_path
            .clone()
            .or_else(android_sdk)
            .map(|path| path::absolute(maa_dirs::expand_tilde(&path)))
            .transpose()
            .map_err(Error::EmulatorRoot)?;
        let program = |dir: &str, name: &str| match &sdk {
            Some(root) => root
                .join(dir)
                .join(format!("{name}{EXE_SUFFIX}"))
                .to_utf8_string()
                .map_err(Error::AvdPathEncoding),
            None => adb::program(name, "device.sdk_path"),
        };
        let adb_path = program("platform-tools", "adb")?;
        let (address, launch) = if let Some(name) = &self.avd_name {
            let mut args = Vec::new();
            if let Some(gpu) = &self.gpu {
                args.extend(["-gpu".to_owned(), gpu.clone()]);
            }
            if self.window != Some(true) {
                args.push("-no-window".to_owned());
            }
            let launch = AvdLaunch {
                name: name.clone(),
                emulator: program("emulator", "emulator")?,
                args,
            };
            (
                self.address
                    .clone()
                    .unwrap_or_else(|| "emulator-5554".into()),
                Some(launch),
            )
        } else {
            let address = match &self.address {
                Some(address) => address.clone(),
                None => find_device(&adb_path)?,
            };
            (address, None)
        };
        let (controller, adb_lite) = match self.controller {
            ctrl::AvdConfig::Adb {
                touch_mode,
                adb_lite,
            } => (AvdController::Adb { touch_mode }, adb_lite),
            ctrl::AvdConfig::ModAvd { adb_lite } => {
                let root = sdk
                    .as_deref()
                    .and_then(Path::parent)
                    .filter(|root| {
                        root.join("extras")
                            .join(format!("{DLL_PREFIX}modavd_extras{DLL_SUFFIX}"))
                            .is_file()
                    })
                    .map(ToUtf8String::to_utf8_string)
                    .transpose()
                    .map_err(Error::AvdPathEncoding)?;
                (AvdController::ModAvd { root }, adb_lite)
            }
        };
        Ok(DeviceKind::Avd {
            adb: AdbConnection {
                adb_path,
                address,
                adb_lite,
            },
            launch,
            controller,
        })
    }
}

impl<C: Default> WindowsEmulatorConfig<C> {
    fn instance(&self, mumu: bool, adb_lite: bool) -> Result<WindowsInstance, Error> {
        let root = match &self.path {
            Some(path) => {
                path::absolute(maa_dirs::expand_tilde(path)).map_err(Error::EmulatorRoot)?
            }
            None => installed_emulator(mumu).ok_or(Error::NoEmulator)?,
        };
        let (bin, manager) = if mumu {
            let bin = if root.join("shell/MuMuManager.exe").is_file() {
                root.join("shell")
            } else {
                root.join("nx_main")
            };
            (bin, "MuMuManager.exe")
        } else {
            (root.clone(), "ldconsole.exe")
        };
        let program = |name: &str| {
            bin.join(name)
                .to_utf8_string()
                .map_err(Error::EmulatorPathEncoding)
        };
        Ok(WindowsInstance {
            path: root.to_utf8_string().map_err(Error::EmulatorPathEncoding)?,
            index: self.index,
            manager: program(manager)?,
            adb_path: program("adb.exe")?,
            adb_lite,
        })
    }
}

/// Returns the installation directory of `MuMu` or `LDPlayer` from the registry.
#[cfg(windows)]
fn installed_emulator(mumu: bool) -> Option<PathBuf> {
    use winreg::enums::{KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};

    let (keys, managers): (&[&str], &[&str]) = if mumu {
        (&["MuMuPlayer", "MuMuPlayer-12.0"], &[
            "nx_main/MuMuManager.exe",
            "shell/MuMuManager.exe",
        ])
    } else {
        (&["leidian14", "leidian9"], &["ldconsole.exe"])
    };
    for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
        for key in keys {
            let name = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{key}");
            let Ok(command) = winreg::HKLM
                .open_subkey_with_flags(name, KEY_READ | view)
                .and_then(|key| key.get_value::<String, _>("UninstallString"))
            else {
                continue;
            };
            let exe = command
                .strip_prefix('"')
                .and_then(|s| s.split_once('"'))
                .map_or(command.as_str(), |(exe, _)| exe);
            if let Some(root) = Path::new(exe).parent()
                && root.is_absolute()
                && managers.iter().any(|manager| root.join(manager).is_file())
            {
                return Some(root.to_owned());
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn installed_emulator(_mumu: bool) -> Option<PathBuf> {
    None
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
    use maa_run_types::{AdbTouchMode, MuMuTouchMode, ScreencapMode};

    use super::*;

    fn resolve(settings: &str) -> DeviceKind {
        let device: DeviceConfig = toml::from_str(settings).unwrap();
        device
            .resolve(|adb_path| panic!("unexpected device discovery with {adb_path}"))
            .unwrap()
    }

    #[test]
    fn win32_controller() {
        use maa_run_types::{Win32Keyboard, Win32Mouse, Win32Screencap};
        let DeviceKind::Win32 { controller, .. } = resolve("type = 'Win32'") else {
            panic!()
        };
        assert_eq!(controller.screencap_method, Win32Screencap::FramePool);
        let DeviceKind::Win32 {
            controller,
            window_name,
            ..
        } = resolve(
            "type = 'Win32'\nwindow_name = 'Game'\n[controller]\ntype = 'Win32'\nscreencap_method = 'PrintWindow'\nmouse_method = 'PostMessage'\nkeyboard_method = 'SendMessage'",
        )
        else {
            panic!()
        };
        assert_eq!(window_name.as_deref(), Some("Game"));
        assert_eq!(controller.screencap_method, Win32Screencap::PrintWindow);
        assert_eq!(controller.mouse_method, Win32Mouse::PostMessage);
        assert_eq!(controller.keyboard_method, Win32Keyboard::SendMessage);
        for extra in [
            "address = 'x'",
            "lifecycle = 'auto'",
            "controller = { type = 'ADB' }",
            "controller = { type = 'Win32', mouse_method = 'unknown' }",
        ] {
            assert!(toml::from_str::<DeviceConfig>(&format!("type = 'Win32'\n{extra}")).is_err());
        }
    }

    fn adb(path: &str, address: &str, config: &str) -> DeviceKind {
        DeviceKind::Generic(Adb {
            adb: AdbConnection {
                adb_path: path::absolute(format!("{path}{EXE_SUFFIX}"))
                    .unwrap()
                    .to_utf8_string()
                    .unwrap(),
                address: address.into(),
                adb_lite: false,
            },
            config: config.into(),
            touch_mode: AdbTouchMode::MaaTouch,
        })
    }

    #[test]
    fn adb_presets() {
        assert_eq!(
            resolve("type = 'MuMuPro'"),
            adb(MUMU_PRO_ADB, "127.0.0.1:16384", config_of_host())
        );
        assert_eq!(
            resolve("type = 'Androws'\nadb_path = 'tools/adb'"),
            adb("tools/adb", "127.0.0.1:5555", "Androws")
        );
        let options = "address = 'device'\nadb_path = '/opt/adb'\n[controller]\ntype = 'ADB'\nconfig = 'Custom'\ntouch_mode = 'MiniTouch'\nadb_lite = true";
        let expected = DeviceKind::Generic(Adb {
            adb: AdbConnection {
                adb_path: path::absolute(format!("/opt/adb{EXE_SUFFIX}"))
                    .unwrap()
                    .to_utf8_string()
                    .unwrap(),
                address: "device".into(),
                adb_lite: true,
            },
            config: "Custom".into(),
            touch_mode: AdbTouchMode::MiniTouch,
        });
        for preset in ["Generic", "MuMuPro", "Androws"] {
            assert_eq!(resolve(&format!("type = '{preset}'\n{options}")), expected);
        }
    }

    #[test]
    fn windows_emulators() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let path = root.path();
        for (kind, adb) in [("MuMu", "nx_main/adb.exe"), ("LDPlayer", "adb.exe")] {
            #[cfg(not(windows))]
            assert!(matches!(
                toml::from_str::<DeviceConfig>(&format!("type = '{kind}'"))?
                    .resolve(|_| unreachable!()),
                Err(Error::NoEmulator)
            ));
            let settings = format!("type = '{kind}'\npath = {path:?}\nindex = 2");
            let device: DeviceConfig = toml::from_str(&settings)?;
            let instance = match resolve(&settings) {
                DeviceKind::MuMu {
                    instance,
                    controller:
                        MuMuController::MuMu {
                            touch_mode: MuMuTouchMode::MaaTouch,
                        },
                }
                | DeviceKind::LdPlayer {
                    instance,
                    controller:
                        LdPlayerController::LdPlayer {
                            touch_mode: AdbTouchMode::MiniTouch,
                        },
                } => instance,
                other => panic!("unexpected preset: {other:?}"),
            };
            assert_eq!(Path::new(&instance.adb_path), path.join(adb));
            assert_eq!(instance.index, 2);
            assert_eq!(device.env_plan(true, true).stop, StopEnv::IfStarted);
            assert!(!device.env_plan(false, true).start);
            let manual: DeviceConfig = toml::from_str(&format!(
                "{settings}\nlifecycle = 'manual'\ncontroller = {{ type = 'ADB' }}"
            ))?;
            assert!(!manual.env_plan(true, true).start);
            assert!(matches!(
                manual.resolve(|_| unreachable!())?,
                DeviceKind::MuMu {
                    controller: MuMuController::Adb { .. },
                    ..
                } | DeviceKind::LdPlayer {
                    controller: LdPlayerController::Adb {
                        touch_mode: AdbTouchMode::MiniTouch
                    },
                    ..
                }
            ));
        }
        Ok(())
    }

    #[test]
    fn find_the_device_without_an_address() -> Result<(), Box<dyn std::error::Error>> {
        let sdk_adb = path::absolute("sdk")?
            .join("platform-tools")
            .join(format!("adb{EXE_SUFFIX}"))
            .to_utf8_string()?;
        for (device, path) in [
            (
                "type = 'Generic'\nadb_path = 'cargo'",
                adb::program("cargo", "device.adb_path")?.as_str(),
            ),
            ("type = 'AVD'\nsdk_path = 'sdk'", sdk_adb.as_str()),
        ] {
            let config: DeviceConfig = toml::from_str(device)?;
            let device = config.resolve(|adb_path| {
                assert!(Path::new(adb_path).is_absolute());
                assert_eq!(adb_path, path);
                Ok("emulator-5554".into())
            })?;
            let (DeviceKind::Generic(Adb { adb, .. })
            | DeviceKind::Avd {
                adb, launch: None, ..
            }) = device
            else {
                panic!("expected a connection without a managed environment");
            };
            assert_eq!(adb.address, "emulator-5554");
            assert_eq!(adb.adb_path, path);
        }
        Ok(())
    }

    #[test]
    fn play_tools() {
        assert_eq!(
            resolve("type = 'PlayCover'"),
            DeviceKind::PlayCover(PlayTools {
                address: "127.0.0.1:1717".into(),
                screencap_mode: ScreencapMode::Default,
            })
        );
        assert_eq!(
            resolve(
                "type = 'PlayCover'\naddress = 'localhost:1717'\n[controller]\ntype = 'PlayTools'\nscreencap_mode = 'SCK'"
            ),
            DeviceKind::PlayCover(PlayTools {
                address: "localhost:1717".into(),
                screencap_mode: ScreencapMode::Sck,
            })
        );
    }
}
