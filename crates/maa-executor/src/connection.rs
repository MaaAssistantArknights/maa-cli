//! Resolve the controller once the environment has identified the running instance.

use maa_run_types::{
    Adb, AdbConnection, AdbTouchMode, AvdController, Connection, Controller, DeviceKind,
    DeviceSpec, LdPlayerController, MuMuController, WindowsInstance,
};

use crate::{
    Error, Result,
    env::{Target, ldplayer_address},
};

fn adb(adb: AdbConnection, config: &str, touch_mode: AdbTouchMode) -> Controller {
    Controller::Adb(Adb {
        adb,
        config: config.to_owned(),
        touch_mode,
    })
}

fn windows(instance: &WindowsInstance, address: String) -> AdbConnection {
    AdbConnection {
        adb_path: instance.adb_path.clone(),
        address,
        adb_lite: instance.adb_lite,
    }
}

pub(crate) fn connect_to(spec: &DeviceSpec, target: &Target) -> Result<Connection> {
    let controller = match (&spec.device, target) {
        (DeviceKind::Win32 { controller, .. }, Target::Win32 { hwnd, pid }) => Controller::Win32 {
            hwnd: *hwnd,
            pid: *pid,
            methods: *controller,
        },
        (DeviceKind::Generic(settings), Target::Fixed) => Controller::Adb(settings.clone()),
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
            Target::MuMu { address },
        ) => {
            let endpoint = windows(instance, address.clone());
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
            Target::LdPlayer { pid },
        ) => {
            let endpoint = windows(instance, ldplayer_address(instance.index));
            match controller {
                LdPlayerController::Adb { touch_mode } => adb(endpoint, "LDPlayer", *touch_mode),
                LdPlayerController::LdPlayer { touch_mode } => Controller::LdPlayer {
                    adb: endpoint,
                    path: instance.path.clone(),
                    index: instance.index,
                    touch_mode: *touch_mode,
                    pid: *pid,
                },
            }
        }
        (
            DeviceKind::Waydroid {
                adb_path,
                adb_lite,
                config,
                touch_mode,
            },
            Target::Waydroid { address },
        ) => adb(
            AdbConnection {
                adb_path: adb_path.clone(),
                address: address.clone(),
                adb_lite: *adb_lite,
            },
            config,
            *touch_mode,
        ),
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
