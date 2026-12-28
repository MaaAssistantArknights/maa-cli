use std::{
    env::{
        self,
        consts::{DLL_PREFIX, DLL_SUFFIX, EXE_SUFFIX},
    },
    path::{self, Path, PathBuf},
};

use maa_run_types::{
    AdbConnection, AvdController, AvdLaunch, DeviceKind, EnvPlan, GenericController,
    LdPlayerController, LinuxControl, MuMuController, PlayTools, StopEnv, WaydroidController,
    WindowsInstance,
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
    Generic {
        #[serde(default)]
        controller: ctrl::GenericConfig,
    },
    #[serde(rename = "AVD")]
    Avd(AvdDevice),
    MuMu(WindowsEmulatorConfig<ctrl::MuMuConfig>),
    #[serde(rename = "LDPlayer")]
    LdPlayer(WindowsEmulatorConfig<ctrl::LdPlayerConfig>),
    MuMuPro {
        #[serde(default)]
        controller: ctrl::AdbOnly,
    },
    Androws {
        #[serde(default)]
        controller: ctrl::AdbOnly,
    },
    Waydroid {
        /// Used for Android boot and game management with either controller.
        adb_path: Option<String>,
        #[serde(default)]
        lifecycle: Lifecycle,
        #[serde(default)]
        controller: ctrl::WaydroidConfig,
    },
    PlayCover {
        #[serde(default)]
        controller: ctrl::PlayCoverConfig,
    },
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct WindowsEmulatorConfig<C: Default> {
    /// The installation directory of the emulator.
    #[cfg_attr(any(test, feature = "schema"), schemars(length(min = 1)))]
    path: PathBuf,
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
        if let Self::MuMu(WindowsEmulatorConfig { path, .. })
        | Self::LdPlayer(WindowsEmulatorConfig { path, .. }) = self
            && path.as_os_str().is_empty()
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

    /// Resolve preset defaults on the submitting host. Dynamic targets stay with the executor.
    pub(super) fn resolve(
        &self,
        find_device: impl FnOnce(&str) -> Result<String, Error>,
    ) -> Result<DeviceKind, Error> {
        Ok(match self {
            Self::Generic { controller } => DeviceKind::Generic {
                controller: match controller {
                    ctrl::GenericConfig::Adb(config) => {
                        config.resolve(|| "adb".into(), config_of_host(), find_device)?
                    }
                    ctrl::GenericConfig::MaaFw(config) => {
                        GenericController::MaaFw(config.resolve())
                    }
                },
            },
            Self::MuMuPro {
                controller: ctrl::AdbOnly::Adb(options),
            } => DeviceKind::Generic {
                controller: options.resolve(
                    || MUMU_PRO_ADB.into(),
                    config_of_host(),
                    |_| Ok("127.0.0.1:16384".into()),
                )?,
            },
            Self::Androws {
                controller: ctrl::AdbOnly::Adb(options),
            } => DeviceKind::Generic {
                controller: options.resolve(adb::androws_adb_path, "Androws", |_| {
                    Ok("127.0.0.1:5555".into())
                })?,
            },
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
                controller,
                ..
            } => DeviceKind::Waydroid {
                adb_path: adb_path.clone().unwrap_or_else(|| "adb".into()),
                controller: match controller {
                    ctrl::WaydroidConfig::Adb {
                        config,
                        touch_mode,
                        adb_lite,
                    } => WaydroidController::Adb {
                        config: config.clone().unwrap_or_else(|| "Waydroid".into()),
                        touch_mode: *touch_mode,
                        adb_lite: *adb_lite,
                    },
                    ctrl::WaydroidConfig::MaaFw(ctrl::LinuxUnit::Linux {
                        wayland_display,
                        screencap,
                        input,
                    }) => WaydroidController::MaaFw {
                        control: LinuxControl {
                            wayland_display: wayland_display.clone(),
                            screencap: screencap.clone(),
                            input: input.clone(),
                        },
                        runtime_dir: None,
                    },
                },
            },
            Self::PlayCover {
                controller:
                    ctrl::PlayCoverConfig::PlayTools {
                        address,
                        screencap_mode,
                    },
            } => DeviceKind::PlayCover(PlayTools {
                address: address.clone().unwrap_or_else(|| "127.0.0.1:1717".into()),
                screencap_mode: *screencap_mode,
            }),
        })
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
            .map(|path| maa_dirs::expand_tilde(&path).into_owned());
        let program = |dir: &str, name: &str| match &sdk {
            Some(root) => root
                .join(dir)
                .join(format!("{name}{EXE_SUFFIX}"))
                .to_utf8_string()
                .map_err(Error::AvdPathEncoding),
            None => Ok(name.to_owned()),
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
                    .map(path::absolute)
                    .transpose()
                    .map_err(Error::EmulatorRoot)?;
                let root = root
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
        let root =
            path::absolute(maa_dirs::expand_tilde(&self.path)).map_err(Error::EmulatorRoot)?;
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
    use maa_run_types::{Adb, AdbTouchMode, MuMuTouchMode, ScreencapMode};

    use super::*;

    fn resolve(settings: &str) -> DeviceKind {
        let device: DeviceConfig = toml::from_str(settings).unwrap();
        device
            .resolve(|adb_path| panic!("unexpected device discovery with {adb_path}"))
            .unwrap()
    }

    fn adb(path: &str, address: &str, config: &str) -> DeviceKind {
        DeviceKind::Generic {
            controller: GenericController::Adb(Adb {
                adb: AdbConnection {
                    adb_path: path.into(),
                    address: address.into(),
                    adb_lite: false,
                },
                config: config.into(),
                touch_mode: AdbTouchMode::MaaTouch,
            }),
        }
    }

    #[test]
    fn adb_presets() {
        assert_eq!(
            resolve("type = 'MuMuPro'"),
            adb(MUMU_PRO_ADB, "127.0.0.1:16384", config_of_host())
        );
        assert_eq!(
            resolve("type = 'Androws'"),
            adb(&adb::androws_adb_path(), "127.0.0.1:5555", "Androws")
        );
        let options = "[controller]\ntype = 'ADB'\naddress = 'device'\nadb_path = '/opt/adb'\nconfig = 'Custom'\ntouch_mode = 'MiniTouch'\nadb_lite = true";
        let expected = DeviceKind::Generic {
            controller: GenericController::Adb(Adb {
                adb: AdbConnection {
                    adb_path: "/opt/adb".into(),
                    address: "device".into(),
                    adb_lite: true,
                },
                config: "Custom".into(),
                touch_mode: AdbTouchMode::MiniTouch,
            }),
        };
        for preset in ["Generic", "MuMuPro", "Androws"] {
            assert_eq!(resolve(&format!("type = '{preset}'\n{options}")), expected);
        }
    }

    #[test]
    fn windows_emulators() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let path = root.path();
        for (kind, adb) in [("MuMu", "nx_main/adb.exe"), ("LDPlayer", "adb.exe")] {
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
        let sdk_adb = Path::new("sdk")
            .join("platform-tools")
            .join(format!("adb{EXE_SUFFIX}"))
            .to_utf8_string()?;
        for (device, path) in [
            (
                "type = 'Generic'\n[controller]\ntype = 'ADB'\nadb_path = '/opt/adb'",
                "/opt/adb",
            ),
            ("type = 'AVD'\nsdk_path = 'sdk'", sdk_adb.as_str()),
        ] {
            let config: DeviceConfig = toml::from_str(device)?;
            let device = config.resolve(|adb_path| {
                assert_eq!(adb_path, path);
                Ok("emulator-5554".into())
            })?;
            let (DeviceKind::Generic {
                controller: GenericController::Adb(Adb { adb, .. }),
            }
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
                "type = 'PlayCover'\n[controller]\ntype = 'PlayTools'\naddress = 'localhost:1717'\nscreencap_mode = 'SCK'"
            ),
            DeviceKind::PlayCover(PlayTools {
                address: "localhost:1717".into(),
                screencap_mode: ScreencapMode::Sck,
            })
        );
    }
}
