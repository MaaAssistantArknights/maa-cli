use maa_run_types::{
    AdbConnection, AdbTouchMode, Connection, Controller, LinuxInput, LinuxScreencap, MaaFw,
    MuMuTouchMode, ScreencapMode,
};
use serde_json::{Value, json};

/// Arguments for MaaCore's instance options, connection extras and async connect.
pub(crate) struct ConnectParams<'a> {
    pub client_type: &'static str,
    pub touch_mode: &'static str,
    pub adb_lite: bool,
    pub adb_path: &'a str,
    pub address: &'a str,
    pub config: &'a str,
    pub extras: Option<Value>,
}

impl<'a> From<&'a Connection> for ConnectParams<'a> {
    fn from(connection: &'a Connection) -> Self {
        let client_type = connection.client_type.to_str();
        let with_adb = |adb: &'a AdbConnection, config: &'a str, touch_mode, extras| Self {
            client_type,
            touch_mode,
            adb_lite: adb.adb_lite,
            adb_path: &adb.adb_path,
            address: &adb.address,
            config,
            extras,
        };
        match &connection.controller {
            Controller::Adb(controller) => with_adb(
                &controller.adb,
                &controller.config,
                adb_touch_mode(controller.touch_mode),
                None,
            ),
            Controller::ModAvd { adb, root } => {
                with_adb(adb, "ModAVD", "ModAvdExtras", Some(json!({ "root": root })))
            }
            Controller::MuMu {
                adb,
                path,
                index,
                touch_mode,
            } => {
                let mut extras = json!({ "path": path, "index": index });
                let mode = match touch_mode {
                    MuMuTouchMode::Adb => "adb",
                    MuMuTouchMode::MiniTouch => "minitouch",
                    MuMuTouchMode::MaaTouch => "maatouch",
                    MuMuTouchMode::MuMu => {
                        extras["touch"] = true.into();
                        "MumuExtras"
                    }
                };
                with_adb(adb, "MuMuEmulator12", mode, Some(extras))
            }
            Controller::LdPlayer {
                adb,
                path,
                index,
                pid,
                touch_mode,
            } => with_adb(
                adb,
                "LDPlayer",
                adb_touch_mode(*touch_mode),
                Some(json!({ "path": path, "index": index, "pid": pid })),
            ),
            Controller::PlayTools(play) => Self {
                client_type,
                touch_mode: "MacPlayTools",
                adb_lite: false,
                adb_path: "",
                address: &play.address,
                config: match play.screencap_mode {
                    ScreencapMode::Default => "CompatMac",
                    ScreencapMode::Bgr => "MacBGR",
                    ScreencapMode::Sck => "MacSCK",
                },
                extras: None,
            },
            Controller::MaaFw(unit) => Self {
                client_type,
                touch_mode: "MaaFw",
                adb_lite: false,
                adb_path: "",
                address: "",
                config: "MaaFw",
                extras: Some(maafw_extras(unit)),
            },
        }
    }
}

fn adb_touch_mode(mode: AdbTouchMode) -> &'static str {
    match mode {
        AdbTouchMode::Adb => "adb",
        AdbTouchMode::MiniTouch => "minitouch",
        AdbTouchMode::MaaTouch => "maatouch",
    }
}

fn maafw_extras(unit: &MaaFw) -> Value {
    match unit {
        MaaFw::AndroidNative(native) => json!({
            "control_unit": "MaaAndroidNativeControlUnit",
            "library_path": native.library_path,
            "screen_resolution": {
                "width": native.screen_resolution.width,
                "height": native.screen_resolution.height,
            },
            "display_id": native.display_id,
            "force_stop": native.force_stop,
        }),
        MaaFw::Linux {
            target_is_pc,
            control,
        } => {
            let mut extras = json!({
                "control_unit": "MaaLinuxControlUnit",
                "target_is_pc": target_is_pc,
            });
            if let Some(path) = &control.wayland_display {
                extras["wlr_socket_path"] = json!(path);
            }
            // MaaLinuxScreencapMethod and MaaLinuxInputMethod in MaaFramework's MaaDef.h.
            match &control.screencap {
                LinuxScreencap::Wlr {} => extras["screencap_method"] = 1.into(),
                LinuxScreencap::PipeWire { node_id } => {
                    extras["screencap_method"] = 4.into();
                    extras["pw_node_id"] = json!(node_id);
                }
            }
            match &control.input {
                LinuxInput::Wlr {} => extras["input_method"] = 1.into(),
                LinuxInput::UInput {
                    device_path,
                    width,
                    height,
                } => {
                    extras["input_method"] = 2.into();
                    extras["uinput_path"] = json!(device_path);
                    extras["uinput_screen_width"] = json!(width);
                    extras["uinput_screen_height"] = json!(height);
                }
                LinuxInput::Libei { socket_path } => {
                    extras["input_method"] = 4.into();
                    extras["eis_socket_path"] = json!(socket_path);
                }
            }
            extras
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_run_types::{Adb, AdbTouchMode as Touch, ClientType, PlayTools};

    use super::*;

    fn check(controller: Controller, config: &str, mode: &str, extras: Option<Value>) {
        let connection = Connection {
            client_type: ClientType::Txwy,
            controller,
        };
        let params = ConnectParams::from(&connection);
        assert_eq!(params.client_type, "txwy");
        let endpoint = match connection.controller {
            Controller::PlayTools(_) => ("", "localhost:1717", false),
            Controller::MaaFw(_) => ("", "", false),
            _ => ("sdk/adb", "emulator-5558", true),
        };
        assert_eq!((params.adb_path, params.address, params.adb_lite), endpoint);
        assert_eq!((params.config, params.touch_mode), (config, mode));
        assert_eq!(params.extras, extras);
    }

    #[test]
    fn adb_controllers() {
        let adb = || AdbConnection {
            adb_path: "sdk/adb".into(),
            address: "emulator-5558".into(),
            adb_lite: true,
        };
        let mumu = |touch_mode| Controller::MuMu {
            adb: adb(),
            path: "MuMu".into(),
            index: 2,
            touch_mode,
        };
        for (touch_mode, mumu_mode, name) in [
            (Touch::Adb, MuMuTouchMode::Adb, "adb"),
            (Touch::MiniTouch, MuMuTouchMode::MiniTouch, "minitouch"),
            (Touch::MaaTouch, MuMuTouchMode::MaaTouch, "maatouch"),
        ] {
            let controller = Adb {
                adb: adb(),
                config: "Androws".into(),
                touch_mode,
            };
            check(Controller::Adb(controller), "Androws", name, None);
            check(
                mumu(mumu_mode),
                "MuMuEmulator12",
                name,
                Some(json!({"path": "MuMu", "index": 2})),
            );
        }
        check(
            mumu(MuMuTouchMode::MuMu),
            "MuMuEmulator12",
            "MumuExtras",
            Some(json!({"path": "MuMu", "index": 2, "touch": true})),
        );
        let ld = Controller::LdPlayer {
            adb: adb(),
            path: "LD".into(),
            index: 2,
            pid: 88u32.try_into().unwrap(),
            touch_mode: Touch::MiniTouch,
        };
        check(
            ld,
            "LDPlayer",
            "minitouch",
            Some(json!({"path": "LD", "index": 2, "pid": 88})),
        );
        let avd = Controller::ModAvd {
            adb: adb(),
            root: "avd".into(),
        };
        check(avd, "ModAVD", "ModAvdExtras", Some(json!({"root": "avd"})));
    }

    #[test]
    fn play_tools() {
        for (screencap_mode, config) in [
            (ScreencapMode::Default, "CompatMac"),
            (ScreencapMode::Bgr, "MacBGR"),
            (ScreencapMode::Sck, "MacSCK"),
        ] {
            let play = PlayTools {
                address: "localhost:1717".into(),
                screencap_mode,
            };
            check(Controller::PlayTools(play), config, "MacPlayTools", None);
        }
    }

    #[test]
    fn maafw_control_units() {
        use maa_run_types::{AndroidNative, LinuxControl, ScreenResolution};

        let unit = |unit, extras| check(Controller::MaaFw(unit), "MaaFw", "MaaFw", Some(extras));
        let width = 1920u32.try_into().unwrap();
        let height = 1080u32.try_into().unwrap();
        let wlr = LinuxControl {
            wayland_display: Some("/run/wayland-1".into()),
            ..LinuxControl::default()
        };
        let linux = |target_is_pc, control| MaaFw::Linux {
            target_is_pc,
            control,
        };
        unit(
            linux(false, wlr.clone()),
            json!({
                "control_unit": "MaaLinuxControlUnit", "target_is_pc": false,
                "screencap_method": 1, "input_method": 1, "wlr_socket_path": "/run/wayland-1",
            }),
        );
        let pipewire = LinuxControl {
            wayland_display: None,
            screencap: LinuxScreencap::PipeWire {
                node_id: 42u32.try_into().unwrap(),
            },
            input: LinuxInput::UInput {
                device_path: "/dev/custom".into(),
                width,
                height,
            },
        };
        unit(
            linux(true, pipewire),
            json!({
                "control_unit": "MaaLinuxControlUnit", "target_is_pc": true,
                "screencap_method": 4, "pw_node_id": 42,
                "input_method": 2, "uinput_path": "/dev/custom",
                "uinput_screen_width": 1920, "uinput_screen_height": 1080,
            }),
        );
        let libei = LinuxControl {
            input: LinuxInput::Libei {
                socket_path: "/run/eis".into(),
            },
            ..wlr
        };
        unit(
            linux(false, libei),
            json!({
                "control_unit": "MaaLinuxControlUnit", "target_is_pc": false,
                "screencap_method": 1, "wlr_socket_path": "/run/wayland-1",
                "input_method": 4, "eis_socket_path": "/run/eis",
            }),
        );
        let native = AndroidNative {
            library_path: "libbridge.so".into(),
            screen_resolution: ScreenResolution { width, height },
            display_id: 3,
            force_stop: true,
        };
        unit(
            MaaFw::AndroidNative(native),
            json!({
                "control_unit": "MaaAndroidNativeControlUnit", "library_path": "libbridge.so",
                "screen_resolution": {"width": 1920, "height": 1080}, "display_id": 3, "force_stop": true,
            }),
        );
    }
}
