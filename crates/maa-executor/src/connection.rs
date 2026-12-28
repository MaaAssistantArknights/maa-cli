//! Resolve the controller once the environment has identified the running instance.

use std::num::NonZeroU32;

use maa_run_types::{
    Adb, AdbConnection, AdbTouchMode, AvdController, Connection, Controller, DeviceKind,
    DeviceSpec, GenericController, LdPlayerController, MaaFw, MuMuController, WaydroidController,
    WindowsInstance,
};

use crate::{Error, Result, env::Target};

fn adb(adb: AdbConnection, config: &str, touch_mode: AdbTouchMode) -> Controller {
    Controller::Adb(Adb {
        adb,
        config: config.to_owned(),
        touch_mode,
    })
}

fn windows(instance: &WindowsInstance, address: &str) -> AdbConnection {
    AdbConnection {
        adb_path: instance.adb_path.clone(),
        address: address.to_owned(),
        adb_lite: instance.adb_lite,
    }
}

pub(crate) fn connect_to(spec: &DeviceSpec, target: &Target) -> Result<Connection> {
    let controller = match (&spec.device, target) {
        (DeviceKind::Generic { controller }, Target::Fixed) => match controller {
            GenericController::Adb(settings) => Controller::Adb(settings.clone()),
            GenericController::MaaFw(unit) => Controller::MaaFw(unit.clone()),
        },
        (DeviceKind::PlayCover(play), Target::Fixed) => Controller::PlayTools(play.clone()),
        (
            DeviceKind::Avd {
                adb: endpoint,
                controller,
                ..
            },
            Target::Fixed,
        ) => match controller {
            AvdController::ModAvd { root: Some(root) } => Controller::ModAvd {
                adb: endpoint.clone(),
                root: root.clone(),
            },
            AvdController::ModAvd { root: None } => {
                adb(endpoint.clone(), "ModAVD", AdbTouchMode::MaaTouch)
            }
            AvdController::Adb { touch_mode } => adb(endpoint.clone(), "ModAVD", *touch_mode),
        },
        (
            DeviceKind::MuMu {
                instance,
                controller,
            },
            Target::Windows(target),
        ) => {
            let endpoint = windows(instance, &target.address);
            match controller {
                MuMuController::Adb { touch_mode } => adb(endpoint, "MuMuEmulator12", *touch_mode),
                MuMuController::MuMu { touch_mode } => Controller::MuMu {
                    adb: endpoint,
                    path: instance.path.clone(),
                    index: instance.index,
                    touch_mode: *touch_mode,
                },
            }
        }
        (
            DeviceKind::LdPlayer {
                instance,
                controller,
            },
            Target::Windows(target),
        ) => {
            let endpoint = windows(instance, &target.address);
            match controller {
                LdPlayerController::Adb { touch_mode } => adb(endpoint, "LDPlayer", *touch_mode),
                LdPlayerController::LdPlayer { touch_mode } => Controller::LdPlayer {
                    adb: endpoint,
                    path: instance.path.clone(),
                    index: instance.index,
                    touch_mode: *touch_mode,
                    pid: target
                        .pid
                        .and_then(NonZeroU32::new)
                        .ok_or(Error::InvalidSpec("LDPlayer did not report its process ID"))?,
                },
            }
        }
        (
            DeviceKind::Waydroid {
                adb_path,
                controller,
            },
            Target::Waydroid { address, display },
        ) => match controller {
            WaydroidController::Adb {
                adb_lite,
                config,
                touch_mode,
            } => adb(
                AdbConnection {
                    adb_path: adb_path.clone(),
                    address: address.clone(),
                    adb_lite: *adb_lite,
                },
                config,
                *touch_mode,
            ),
            WaydroidController::MaaFw { control, .. } => {
                let mut control = control.clone();
                control.wayland_display.clone_from(display);
                Controller::MaaFw(MaaFw::Linux {
                    target_is_pc: false,
                    control,
                })
            }
        },
        _ => {
            return Err(Error::InvalidSpec(
                "the running instance does not match the device",
            ));
        }
    };
    Ok(Connection {
        client_type: spec.client_type,
        controller,
    })
}
