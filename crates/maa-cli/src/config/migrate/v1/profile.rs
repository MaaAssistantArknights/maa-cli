use anyhow::{Context, Result};
use maa_config::profile::Profile;
use maa_json_ext::{insert, object};
use maa_types::{ClientType, TouchMode};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::legacy::asst::{AsstConfig, Preset};

/// Converts a profile. Settings that it does not mention get the defaults of config v2.
pub(super) fn convert(value: Value, notes: &mut Vec<String>) -> Result<Value> {
    let auto_reconnect = value.pointer("/behavior/auto_reconnect");
    let auto_reconnect = auto_reconnect.and_then(Value::as_bool);
    let AsstConfig {
        connection,
        resource,
        static_options,
        instance_options,
        behavior: _,
    } = AsstConfig::deserialize(value)?;

    let global_resource = resource.global_resource.as_deref();
    let client = match global_resource.filter(|name| !name.as_os_str().is_empty()) {
        Some(name) => name
            .to_string_lossy()
            .parse::<ClientType>()
            .with_context(|| format!("`resource.global_resource`: {}", name.display()))?,
        None => {
            notes.push(
                "`client_type`: a profile of config v1 does not contain it. Change `Official` if \
                 you play on `Bilibili` or if the task files are for another client"
                    .to_owned(),
            );
            ClientType::Official
        }
    };

    let preset = match (connection.preset, instance_options.touch_mode) {
        (Preset::Adb, Some(TouchMode::MacPlayTools)) => Preset::PlayCover,
        (preset, _) => preset,
    };
    let kind = match preset {
        Preset::Adb => "Generic",
        _ => preset.to_str(),
    };
    let mut converted = object!("type" => kind);
    let mut controller = Map::new();
    if matches!(preset, Preset::PlayCover) {
        let mode = match connection.config.as_deref() {
            Some("MacBGR") => Some("BGR"),
            Some("MacSCK") => Some("SCK"),
            _ => None,
        };
        insert!(
            controller,
            "type" => "PlayTools",
            "address" => @if_some connection.address,
            "screencap_mode" => @if_some mode,
        );
    } else {
        insert!(controller, "type" => "ADB");
        if matches!(preset, Preset::Waydroid) {
            insert!(converted, "adb_path" => @if_some connection.adb_path);
            notes.push(
                "`device.lifecycle`: it decides whether to start and stop Waydroid, which depended \
                 on the task file before. The default `auto` stops it only if it was not running"
                    .to_owned(),
            );
        } else {
            insert!(
                controller,
                "address" => @if_some connection.address,
                "adb_path" => @if_some connection.adb_path,
            );
        }
        let touch_mode = match instance_options.touch_mode {
            Some(TouchMode::Adb) => Some("ADB"),
            Some(TouchMode::MiniTouch) => Some("MiniTouch"),
            Some(TouchMode::MaaTouch) => Some("MaaTouch"),
            Some(TouchMode::MaaFwAdb) => {
                notes.push(
                    "`device.controller.touch_mode`: replaced `MaaFwAdb` with `MaaTouch`. The \
                     emulator-specific enhancements of `MaaFwAdb` are no longer available"
                        .to_owned(),
                );
                Some("MaaTouch")
            }
            Some(TouchMode::ModAvdExtras) => {
                notes.push(
                    "`device.controller.touch_mode`: using `MaaTouch` for ADB. Select the `AVD` \
                     device with its default `ModAVD` controller to use `ModAvdExtras`"
                        .to_owned(),
                );
                Some("MaaTouch")
            }
            Some(TouchMode::MacPlayTools) => anyhow::bail!(
                "`MacPlayTools` requires a PlayCover profile, it cannot control `{kind}`"
            ),
            None => {
                notes.push(
                    "`device.controller.touch_mode`: it was not set, which meant `MiniTouch`. The \
                     default of config v2 is `MaaTouch`"
                        .to_owned(),
                );
                None
            }
        };
        insert!(
            controller,
            "config" => @if_some connection.config,
            "touch_mode" => @if_some touch_mode,
            "adb_lite" => @if_some instance_options.adb_lite_enabled,
        );
        if resource.platform_diff_resource.is_some() {
            notes.push(
                "`resource.platform_diff_resource` is removed, because only `PlayCover` needs \
                 resources for iOS"
                    .to_owned(),
            );
        }
    }
    if controller.len() > 1 {
        insert!(converted, "controller" => controller);
    }
    if instance_options.kill_adb_on_exit == Some(true) {
        notes.push("`instance_options.kill_adb_on_exit` is removed".to_owned());
    }

    if auto_reconnect.is_none() {
        notes.push(
            "`behavior.auto_reconnect`: it was not set, which meant to always reconnect. The \
             default of config v2 is `once` for each account"
                .to_owned(),
        );
    }
    let mut behavior = object!();
    insert!(
        behavior,
        "auto_reconnect" => @if_some auto_reconnect.map(|on| if on { "always" } else { "never" }),
        "deployment_with_pause" => @if_some instance_options.deployment_with_pause,
    );
    let inference_engine = match (static_options.gpu_ocr, static_options.cpu_ocr) {
        (Some(gpu), _) => Some(gpu.to_string()),
        (None, Some(true)) => Some("cpu".to_owned()),
        _ => None,
    };
    let mut advanced = object!();
    insert!(
        advanced,
        "inference_engine" => @if_some inference_engine,
        "user_resource" => @if_some resource.user_resource.then_some(true),
    );

    let is_used = |table: &Value| table.as_object().is_some_and(|table| !table.is_empty());
    let profile = object!(
        "version" => 2,
        "client_type" => client.to_str(),
        "device" => converted,
        "behavior" => @if_some Some(behavior).filter(is_used),
        "advanced" => @if_some Some(advanced).filter(is_used),
    );
    Profile::deserialize(&profile)?;
    Ok(profile)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::json;

    use super::*;

    /// Returns the profile and the settings that are named in the notes.
    fn migrate(toml: &str) -> (Value, Vec<String>) {
        let mut notes = Vec::new();
        let profile = convert(toml::from_str(toml).unwrap(), &mut notes).unwrap();
        let name = |note: &String| note.split('`').nth(1).unwrap().to_owned();
        (profile, notes.iter().map(name).collect())
    }

    #[test]
    fn example() {
        let example = include_str!("../../../../fixtures/v1/profile.toml");
        let (profile, notes) = migrate(example);
        assert_eq!(
            profile,
            json!({
                "version": 2,
                "client_type": "YoStarEN",
                "device": {
                    "type": "Generic",
                    "controller": {
                        "type": "ADB",
                        "address": "emulator-5554",
                        "adb_path": "adb",
                        "config": "CompatMac",
                        "touch_mode": "MaaTouch",
                        "adb_lite": false,
                    },
                },
                "behavior": {"deployment_with_pause": false},
                "advanced": {"inference_engine": "1", "user_resource": true},
            })
        );
        assert_eq!(notes, [
            "resource.platform_diff_resource",
            "behavior.auto_reconnect"
        ]);
    }

    #[test]
    fn only_what_is_set() {
        let (profile, notes) = migrate("");
        assert_eq!(
            profile,
            json!({"version": 2, "client_type": "Official", "device": {"type": "Generic"}})
        );
        assert_eq!(notes, [
            "client_type",
            "device.controller.touch_mode",
            "behavior.auto_reconnect"
        ]);
    }

    #[test]
    fn empty_values_are_not_set() {
        let profile = json!({
            "resource": {"global_resource": ""},
            "instance_options": {"touch_mode": null},
        });
        let mut notes = Vec::new();
        assert_eq!(
            convert(profile, &mut notes).unwrap(),
            json!({"version": 2, "client_type": "Official", "device": {"type": "Generic"}})
        );
        assert_eq!(notes.len(), 3);
    }

    #[test]
    fn devices() {
        for (toml, device, expected) in [
            (
                "connection = { type = 'PlayTools', address = 'localhost:1717', config = 'MacSCK' }
                 resource.platform_diff_resource = 'iOS'
                 instance_options.touch_mode = 'MacPlayTools'",
                json!({
                    "type": "PlayCover",
                    "controller": {
                        "type": "PlayTools",
                        "address": "localhost:1717",
                        "screencap_mode": "SCK",
                    },
                }),
                vec!["client_type"],
            ),
            (
                "instance_options.touch_mode = 'MacPlayTools'",
                json!({"type": "PlayCover"}),
                vec!["client_type"],
            ),
            (
                "connection = { type = 'PlayCover', config = 'CompatMac' }",
                json!({"type": "PlayCover"}),
                vec!["client_type"],
            ),
            (
                "connection = { preset = 'Waydroid', device = '192.168.240.112:5555', adb_path = '/local/adb' }
                 instance_options = { touch_mode = 'MaaFwAdb', kill_adb_on_exit = true }",
                json!({
                    "type": "Waydroid",
                    "adb_path": "/local/adb",
                    "controller": {"type": "ADB", "touch_mode": "MaaTouch"},
                }),
                vec![
                    "client_type",
                    "device.lifecycle",
                    "device.controller.touch_mode",
                    "instance_options.kill_adb_on_exit",
                ],
            ),
        ] {
            let toml = format!("behavior.auto_reconnect = true\n{toml}");
            let (profile, notes) = migrate(&toml);
            assert_eq!(profile["device"], device);
            assert_eq!(notes, expected);
        }
    }

    #[test]
    fn options() {
        for (toml, name, expected) in [
            (
                "behavior.auto_reconnect = true",
                "behavior",
                json!({"auto_reconnect": "always"}),
            ),
            (
                "behavior.auto_reconnect = false",
                "behavior",
                json!({"auto_reconnect": "never"}),
            ),
            (
                "static_options.cpu_ocr = true",
                "advanced",
                json!({"inference_engine": "cpu"}),
            ),
            (
                "static_options = { cpu_ocr = true, gpu_ocr = 'webgpu:0' }",
                "advanced",
                json!({"inference_engine": "webgpu:0"}),
            ),
        ] {
            assert_eq!(migrate(toml).0[name], expected);
        }
    }
}
