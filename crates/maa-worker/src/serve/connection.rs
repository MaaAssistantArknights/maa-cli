use maa_run_types::{
    AdbConnection, AdbTouchMode, Connection, Controller, MuMuTouchMode, ScreencapMode,
};
use serde_json::{Value, json};

/// Arguments for MaaCore's instance options, connection extras and async connect.
pub(crate) enum ConnectParams<'a> {
    Connect(Endpoint<'a>),
    Attach {
        client_type: &'static str,
        hwnd: std::num::NonZeroUsize,
        pid: std::num::NonZeroU32,
        methods: maa_run_types::Win32Methods,
    },
}

pub(crate) struct Endpoint<'a> {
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
        let with_adb = |adb: &'a AdbConnection, config: &'a str, touch_mode, extras| Endpoint {
            client_type,
            touch_mode,
            adb_lite: adb.adb_lite,
            adb_path: &adb.adb_path,
            address: &adb.address,
            config,
            extras,
        };
        Self::Connect(match &connection.controller {
            Controller::Win32 { hwnd, pid, methods } => {
                return Self::Attach {
                    client_type,
                    hwnd: *hwnd,
                    pid: *pid,
                    methods: *methods,
                };
            }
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
            Controller::PlayTools(play) => Endpoint {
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
        })
    }
}

fn adb_touch_mode(mode: AdbTouchMode) -> &'static str {
    match mode {
        AdbTouchMode::Adb => "adb",
        AdbTouchMode::MiniTouch => "minitouch",
        AdbTouchMode::MaaTouch => "maatouch",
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
        let ConnectParams::Connect(params) = ConnectParams::from(&connection) else {
            panic!("expected a standard connection")
        };
        assert_eq!(params.client_type, "txwy");
        let endpoint = match connection.controller {
            Controller::PlayTools(_) => ("", "localhost:1717", false),
            _ => ("sdk/adb", "emulator-5558", true),
        };
        assert_eq!((params.adb_path, params.address, params.adb_lite), endpoint);
        assert_eq!((params.config, params.touch_mode), (config, mode));
        assert_eq!(params.extras, extras);
    }

    #[test]
    fn win32_uses_attach_instead_of_adb() {
        let connection = Connection {
            client_type: ClientType::Official,
            controller: Controller::Win32 {
                hwnd: 123usize.try_into().unwrap(),
                pid: 42u32.try_into().unwrap(),
                methods: maa_run_types::Win32Methods::default(),
            },
        };
        let ConnectParams::Attach {
            client_type,
            hwnd,
            pid,
            methods,
        } = (&connection).into()
        else {
            panic!()
        };
        assert_eq!(client_type, "Official");
        assert_eq!((hwnd.get(), pid.get()), (123, 42));
        assert_eq!(
            (
                methods.screencap_method as u64,
                methods.mouse_method as u64,
                methods.keyboard_method as u64
            ),
            (2, 256, 2)
        );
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
}
