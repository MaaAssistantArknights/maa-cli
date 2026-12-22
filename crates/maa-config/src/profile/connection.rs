use std::fmt;

use maa_daemon::{ConnectionPlan, InstanceOptions};
use maa_types::TouchMode;
use serde::{
    Deserialize, Deserializer,
    de::{Error as _, IgnoredAny, MapAccess, Visitor},
};

use super::{Error, adb, error::Result};

const MUMU_PRO_ADB: &str =
    "/Applications/MuMuPlayer.app/Contents/MacOS/MuMuEmulator.app/Contents/MacOS/tools/adb";

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Connection {
    Adb {
        address: Option<String>,
        options: AdbOptions,
    },
    MuMuPro {
        address: Option<String>,
        options: AdbOptions,
    },
    Androws {
        address: Option<String>,
        options: AdbOptions,
    },
    Waydroid {
        options: AdbOptions,
        lifecycle: Lifecycle,
    },
    PlayCover {
        address: Option<String>,
        screencap_mode: ScreencapMode,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct AdbOptions {
    adb_path: Option<String>,
    touch_mode: Option<TouchMode>,
    adb_lite: Option<bool>,
    kill_adb_on_exit: Option<bool>,
    config: Option<String>,
}

/// Who starts and stops the environment that hosts the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub(super) enum Lifecycle {
    #[default]
    Auto,
    Managed,
    Keep,
    Manual,
}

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

impl Connection {
    pub(super) fn set_address(&mut self, new: String) -> Result<()> {
        match self {
            Self::Adb { address, .. }
            | Self::MuMuPro { address, .. }
            | Self::Androws { address, .. }
            | Self::PlayCover { address, .. } => {
                *address = Some(new);
                Ok(())
            }
            Self::Waydroid { .. } => Err(Error::WaydroidAddress(new)),
        }
    }

    /// `None` if there is no environment apart from the game that could be started or stopped.
    pub(super) fn lifecycle(&self) -> Option<Lifecycle> {
        match self {
            Self::Waydroid { lifecycle, .. } => Some(*lifecycle),
            _ => None,
        }
    }

    pub(super) fn platform_resource(&self) -> Option<&'static str> {
        match self {
            Self::PlayCover { .. } => Some("iOS"),
            _ => None,
        }
    }

    pub(super) fn instance_options(&self) -> InstanceOptions {
        match self {
            Self::Adb { options, .. }
            | Self::MuMuPro { options, .. }
            | Self::Androws { options, .. }
            | Self::Waydroid { options, .. } => InstanceOptions {
                touch_mode: options.touch_mode,
                adb_lite_enabled: options.adb_lite,
                kill_adb_on_exit: options.kill_adb_on_exit,
                ..Default::default()
            },
            Self::PlayCover { .. } => InstanceOptions {
                touch_mode: Some(TouchMode::MacPlayTools),
                ..Default::default()
            },
        }
    }

    /// Fill in all defaults. `find_device` gets the path of ADB and is only called for an `ADB`
    /// connection without an address.
    pub(super) fn plan(
        &self,
        find_device: impl FnOnce(&str) -> Result<String>,
    ) -> Result<ConnectionPlan> {
        let or = |value: &Option<String>, default: &str| {
            value.clone().unwrap_or_else(|| default.to_owned())
        };
        let adb = |options: &AdbOptions, default: &str| {
            adb::resolve_path(&or(&options.adb_path, default))
        };

        Ok(match self {
            Self::Adb { address, options } => {
                let adb_path = adb(options, "adb");
                let address = match address {
                    Some(address) => address.clone(),
                    None => find_device(&adb_path)?,
                };
                ConnectionPlan::Adb {
                    adb_path,
                    address,
                    config: or(&options.config, config_of_host()),
                }
            }
            Self::MuMuPro { address, options } => ConnectionPlan::Adb {
                adb_path: adb(options, MUMU_PRO_ADB),
                address: or(address, "127.0.0.1:16384"),
                config: or(&options.config, config_of_host()),
            },
            Self::Androws { address, options } => ConnectionPlan::Adb {
                adb_path: match &options.adb_path {
                    Some(path) => adb::resolve_path(path),
                    None => adb::androws_adb_path(),
                },
                address: or(address, "127.0.0.1:5555"),
                config: or(&options.config, "Androws"),
            },
            Self::Waydroid { options, .. } => ConnectionPlan::Waydroid {
                adb_path: adb(options, "adb"),
                config: or(&options.config, "Waydroid"),
            },
            Self::PlayCover {
                address,
                screencap_mode,
            } => ConnectionPlan::PlayCover {
                address: or(address, "127.0.0.1:1717"),
                // MaaCore takes the screenshot method from the name of the config. Any other name
                // selects the default.
                config: match screencap_mode {
                    ScreencapMode::Default => "CompatMac",
                    ScreencapMode::Bgr => "MacBGR",
                    ScreencapMode::Sck => "MacSCK",
                }
                .to_owned(),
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

#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
enum ConnectionType {
    #[serde(rename = "ADB")]
    Adb,
    MuMuPro,
    Androws,
    Waydroid,
    PlayCover,
}

impl ConnectionType {
    fn name(self) -> &'static str {
        match self {
            Self::Adb => "ADB",
            Self::MuMuPro => "MuMuPro",
            Self::Androws => "Androws",
            Self::Waydroid => "Waydroid",
            Self::PlayCover => "PlayCover",
        }
    }

    fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Adb | Self::MuMuPro | Self::Androws => &[
                "address",
                "adb_path",
                "touch_mode",
                "adb_lite",
                "kill_adb_on_exit",
                "config",
            ],
            Self::Waydroid => &[
                "adb_path",
                "touch_mode",
                "adb_lite",
                "kill_adb_on_exit",
                "config",
                "lifecycle",
            ],
            Self::PlayCover => &["address", "screencap_mode"],
        }
    }
}

/// Not derived with `#[serde(tag = "type")]`: that reports a wrong field without the connection
/// type, and a wrong value without its position in the file.
impl<'de> Deserialize<'de> for Connection {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(ConnectionVisitor)
    }
}

struct ConnectionVisitor;

impl<'de> Visitor<'de> for ConnectionVisitor {
    type Value = Connection;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a connection with a `type`")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Connection, A::Error> {
        let mut connection_type = None;
        let mut address = None;
        let mut options = AdbOptions::default();
        let mut lifecycle = None;
        let mut screencap_mode = None;

        let mut fields = Vec::new();
        while let Some(field) = map.next_key::<String>()? {
            match field.as_str() {
                "type" => {
                    connection_type = Some(map.next_value::<ConnectionType>()?);
                    continue;
                }
                "address" => address = map.next_value()?,
                "adb_path" => options.adb_path = map.next_value()?,
                "touch_mode" => options.touch_mode = map.next_value()?,
                "adb_lite" => options.adb_lite = map.next_value()?,
                "kill_adb_on_exit" => options.kill_adb_on_exit = map.next_value()?,
                "config" => options.config = map.next_value()?,
                "lifecycle" => lifecycle = map.next_value()?,
                "screencap_mode" => screencap_mode = map.next_value()?,
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
            fields.push(field);
        }

        let connection_type = connection_type.ok_or_else(|| A::Error::missing_field("type"))?;
        let name = connection_type.name();
        let accepted = connection_type.fields();
        if let Some(field) = fields
            .iter()
            .find(|field| !accepted.contains(&field.as_str()))
        {
            let accepted = accepted.join("`, `");
            return Err(A::Error::custom(format_args!(
                "connection type `{name}` does not accept `{field}`, expected one of \
                 `{accepted}`"
            )));
        }
        if options.touch_mode == Some(TouchMode::MacPlayTools) {
            return Err(A::Error::custom(format_args!(
                "connection type `{name}` does not support the touch mode `MacPlayTools`, which \
                 is always used by `PlayCover`"
            )));
        }

        Ok(match connection_type {
            ConnectionType::Adb => Connection::Adb { address, options },
            ConnectionType::MuMuPro => Connection::MuMuPro { address, options },
            ConnectionType::Androws => Connection::Androws { address, options },
            ConnectionType::Waydroid => Connection::Waydroid {
                options,
                lifecycle: lifecycle.unwrap_or_default(),
            },
            ConnectionType::PlayCover => Connection::PlayCover {
                address,
                screencap_mode: screencap_mode.unwrap_or_default(),
            },
        })
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod schema {
    use std::borrow::Cow;

    use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
    use serde_json::{Map, Value, json};

    use super::{Connection, ConnectionType, Lifecycle, ScreencapMode};

    /// All fields. Which ones a connection accepts is decided by [`ConnectionType::fields`].
    #[expect(dead_code, reason = "only describes the fields")]
    #[derive(JsonSchema)]
    struct Fields {
        /// The serial number or network address of the device
        address: String,
        /// The path of the ADB executable
        adb_path: String,
        #[schemars(schema_with = "crate::schema::adb_touch_mode")]
        touch_mode: (),
        /// Use the ADB client of MaaCore instead of the ADB executable where possible
        adb_lite: bool,
        /// Stop the ADB server when MaaCore exits
        kill_adb_on_exit: bool,
        /// The name of the connection config of MaaCore
        config: String,
        /// Whether maa-cli starts Waydroid, and stops it if the task file has `close_game: true`.
        ///
        /// - `auto`: start it, and stop it if it was not running before
        /// - `managed`: start and stop it
        /// - `keep`: only start it
        /// - `manual`: neither start nor stop it
        lifecycle: Lifecycle,
        /// How MaaCore takes screenshots
        screencap_mode: ScreencapMode,
    }

    impl JsonSchema for Connection {
        fn schema_name() -> Cow<'static, str> {
            "Connection".into()
        }

        fn json_schema(generator: &mut SchemaGenerator) -> Schema {
            let fields = Fields::json_schema(generator).to_value();
            let types = ConnectionType::json_schema(generator).to_value();
            let variants: Vec<_> = types["enum"]
                .as_array()
                .unwrap()
                .iter()
                .map(|name| {
                    let connection_type: ConnectionType =
                        serde_json::from_value(name.clone()).unwrap();
                    let mut properties = Map::new();
                    properties.insert("type".to_owned(), json!({ "const": name }));
                    for field in connection_type.fields() {
                        let schema = &fields["properties"][field];
                        assert_ne!(schema, &Value::Null, "`{field}` is missing in `Fields`");
                        properties.insert((*field).to_owned(), schema.clone());
                    }
                    json!({
                        "properties": properties,
                        "required": ["type"],
                        "additionalProperties": false,
                    })
                })
                .collect();
            json_schema!({ "type": "object", "oneOf": variants })
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn parse(connection: &str) -> Connection {
        toml::from_str(connection).unwrap()
    }

    fn message(connection: &str) -> String {
        toml::from_str::<Connection>(connection)
            .unwrap_err()
            .message()
            .to_owned()
    }

    fn plan(connection: &str) -> ConnectionPlan {
        parse(connection)
            .plan(|adb_path| panic!("must not look for devices with {adb_path}"))
            .unwrap()
    }

    fn adb_plan(adb_path: &str, address: &str, config: &str) -> ConnectionPlan {
        ConnectionPlan::Adb {
            adb_path: adb_path.to_owned(),
            address: address.to_owned(),
            config: config.to_owned(),
        }
    }

    #[test]
    fn defaults() {
        assert_eq!(
            plan("type = 'MuMuPro'"),
            adb_plan(MUMU_PRO_ADB, "127.0.0.1:16384", config_of_host())
        );
        assert_eq!(
            plan("type = 'Androws'"),
            adb_plan(&adb::androws_adb_path(), "127.0.0.1:5555", "Androws")
        );
        assert_eq!(plan("type = 'Waydroid'"), ConnectionPlan::Waydroid {
            adb_path: "adb".to_owned(),
            config: "Waydroid".to_owned(),
        });
        for connection in ["ADB", "MuMuPro", "Androws", "Waydroid"] {
            assert_eq!(
                parse(&format!("type = '{connection}'")).instance_options(),
                InstanceOptions::default()
            );
        }
    }

    #[test]
    fn config_depends_on_the_host() {
        #[cfg(target_os = "macos")]
        assert_eq!(config_of_host(), "CompatMac");
        #[cfg(target_os = "linux")]
        assert_eq!(config_of_host(), "CompatPOSIXShell");
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        assert_eq!(config_of_host(), "General");
    }

    #[test]
    fn explicit_adb_settings() {
        const OPTIONS: &str = r#"
            adb_path = "/opt/adb"
            touch_mode = "MiniTouch"
            adb_lite = true
            kill_adb_on_exit = true
            config = "Custom"
        "#;
        for connection in ["ADB", "MuMuPro", "Androws"] {
            let connection = format!("type = '{connection}'\naddress = 'device'\n{OPTIONS}");
            assert_eq!(plan(&connection), adb_plan("/opt/adb", "device", "Custom"));
        }
        assert_eq!(
            plan(&format!("type = 'Waydroid'\n{OPTIONS}")),
            ConnectionPlan::Waydroid {
                adb_path: "/opt/adb".to_owned(),
                config: "Custom".to_owned(),
            }
        );

        for connection in ["ADB", "MuMuPro", "Androws", "Waydroid"] {
            let connection = parse(&format!("type = '{connection}'\n{OPTIONS}"));
            assert_eq!(connection.instance_options(), InstanceOptions {
                touch_mode: Some(TouchMode::MiniTouch),
                adb_lite_enabled: Some(true),
                kill_adb_on_exit: Some(true),
                ..Default::default()
            });
        }
    }

    #[test]
    fn find_the_device_without_an_address() {
        let connection = parse("type = 'ADB'\nadb_path = '/opt/adb'\nconfig = 'General'");
        let plan = connection.plan(|adb_path| {
            assert_eq!(adb_path, "/opt/adb");
            Ok("emulator-5554".to_owned())
        });
        assert_eq!(
            plan.unwrap(),
            adb_plan("/opt/adb", "emulator-5554", "General")
        );

        let plan = connection.plan(|_| Err(Error::NoDevice { others: vec![] }));
        assert!(matches!(plan, Err(Error::NoDevice { .. })));
    }

    #[test]
    fn screencap_modes_of_playcover() {
        for (mode, config) in [
            ("Default", "CompatMac"),
            ("BGR", "MacBGR"),
            ("SCK", "MacSCK"),
        ] {
            assert_eq!(
                plan(&format!(
                    "type = 'PlayCover'\naddress = 'localhost:1717'\nscreencap_mode = '{mode}'"
                )),
                ConnectionPlan::PlayCover {
                    address: "localhost:1717".to_owned(),
                    config: config.to_owned(),
                }
            );
        }
    }

    #[test]
    fn reject_fields_of_other_connection_types() {
        const ADB: &str =
            "`address`, `adb_path`, `touch_mode`, `adb_lite`, `kill_adb_on_exit`, `config`";
        const WAYDROID: &str =
            "`adb_path`, `touch_mode`, `adb_lite`, `kill_adb_on_exit`, `config`, `lifecycle`";
        const PLAY_COVER: &str = "`address`, `screencap_mode`";

        for (connection, field, value, accepted) in [
            ("ADB", "lifecycle", "'auto'", ADB),
            ("ADB", "port", "5555", ADB),
            ("MuMuPro", "lifecycle", "'auto'", ADB),
            ("Androws", "screencap_mode", "'SCK'", ADB),
            ("Waydroid", "address", "'127.0.0.1:5555'", WAYDROID),
            ("PlayCover", "adb_path", "'adb'", PLAY_COVER),
            ("PlayCover", "config", "'MacSCK'", PLAY_COVER),
            ("PlayCover", "touch_mode", "'MacPlayTools'", PLAY_COVER),
        ] {
            let expected = format!(
                "connection type `{connection}` does not accept `{field}`, expected one of \
                 {accepted}"
            );
            // The order of the fields does not matter.
            for profile in [
                format!("type = '{connection}'\n{field} = {value}"),
                format!("{field} = {value}\ntype = '{connection}'"),
            ] {
                assert_eq!(message(&profile), expected);
            }
        }
    }

    #[test]
    fn wrong_values_are_reported_with_their_position() {
        let connection = "connection:\n  type: ADB\n  adb_lite: fast\n";
        #[derive(Debug, Deserialize)]
        struct Profile {
            #[expect(dead_code, reason = "Only the error is checked")]
            connection: Connection,
        }
        assert_eq!(
            yaml_serde::from_str::<Profile>(connection)
                .unwrap_err()
                .to_string(),
            "connection.adb_lite: invalid type: string \"fast\", expected a boolean at line 3 \
             column 13"
        );
    }

    #[test]
    fn reject_malformed_connections() {
        for (connection, expected) in [
            ("address = 'device'", "missing field `type`"),
            (
                "type = 'General'",
                "unknown variant `General`, expected one of `ADB`, `MuMuPro`, `Androws`, \
                 `Waydroid`, `PlayCover`",
            ),
            (
                "type = 'Waydroid'\nlifecycle = 'never'",
                "unknown variant `never`, expected one of `auto`, `managed`, `keep`, `manual`",
            ),
            (
                "type = 'ADB'\ntouch_mode = 'MacPlayTools'",
                "connection type `ADB` does not support the touch mode `MacPlayTools`, which is \
                 always used by `PlayCover`",
            ),
        ] {
            assert_eq!(message(connection), expected);
        }
    }
}
