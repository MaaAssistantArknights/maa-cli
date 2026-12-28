use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use maa_json_ext::{Map, Value, insert, object};
use maa_question::{Choice, Confirm, Inquiry, Resolver, Select};

use super::{Filetype, FromFile, is_v2, read_version};
use crate::{context::AppContext, legacy::task::TaskConfigTemplate};

fn confirm(resolver: &mut Resolver<'_>, description: &'static str, default: bool) -> Result<bool> {
    Ok(Confirm::new()
        .with_description(description)
        .with_default(default)
        .resolve(resolver)?)
}

fn select(
    resolver: &mut Resolver<'_>,
    description: &'static str,
    choices: &[(&str, &'static str)],
    default: &str,
) -> Result<String> {
    let default_index = choices.iter().position(|&(value, _)| value == default);
    let choices = choices.iter().map(|&(value, hint)| {
        let choice = Choice::new(value.to_owned());
        if hint.is_empty() {
            choice
        } else {
            choice.with_description(hint)
        }
    });
    Ok(Select::<String>::new(choices)
        .and_then(|question| question.with_default_index(default_index? + 1))
        .with_context(|| format!("Invalid default for {description}"))?
        .with_description(description)
        .resolve(resolver)?)
}

fn override_value(
    resolver: &mut Resolver<'_>,
    description: &'static str,
    default: &str,
) -> Result<Option<String>> {
    let value = Inquiry::new()
        .with_description(description)
        .with_default(default.to_owned())
        .resolve(resolver)?;
    Ok((value != default).then_some(value))
}

#[cfg(windows)]
fn emulator_path(kind: &str) -> Option<String> {
    use winreg::enums::{KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};

    let (keys, managers): (&[&str], &[&str]) = match kind {
        "MuMu" => (&["MuMuPlayer", "MuMuPlayer-12.0"], &[
            "nx_main/MuMuManager.exe",
            "shell/MuMuManager.exe",
        ]),
        "LDPlayer" => (&["leidian14", "leidian9"], &["ldconsole.exe"]),
        _ => return None,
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
                return Some(root.to_string_lossy().into_owned());
            }
        }
    }
    None
}

/// Returns the device and whether to ask for the remaining advanced options.
fn device(resolver: &mut Resolver<'_>) -> Result<(Value, bool)> {
    let kind = select(
        resolver,
        "device type",
        &[
            ("MuMuPro", "macOS"),
            ("PlayCover", "macOS"),
            ("Waydroid", "Linux"),
            ("Androws", "Windows, Tencent Androws emulator"),
            ("Generic", "other devices"),
            ("AVD", "Android Emulator or ModAVD"),
            ("MuMu", "Windows"),
            ("LDPlayer", "Windows"),
        ],
        "Generic",
    )?;
    let mut device = Map::new();
    insert!(device, "type" => kind.as_str());
    let (default, hint) = match kind.as_str() {
        "MuMu" | "LDPlayer" => {
            let path = Inquiry::<String>::new().with_description("emulator installation directory");
            #[cfg(windows)]
            let path = match emulator_path(&kind) {
                Some(default) => path.with_default(default),
                None => path,
            };
            let path = path.resolve(resolver)?;
            let index = Inquiry::new()
                .with_description("instance index")
                .with_default(0u16)
                .resolve(resolver)?;
            insert!(device, "path" => path, "index" => @if_some (index != 0).then_some(index));
            (kind.as_str(), Some("fast screenshots"))
        }
        "AVD" => {
            insert!(device,
                "avd_name" => @if_some override_value(resolver, "AVD name to start and stop", "none")?,
                "sdk_path" => @if_some override_value(resolver, "Android SDK directory", "auto")?,
            );
            (
                "ModAVD",
                Some("fast screenshots and input, download ModAVDExtras if needed"),
            )
        }
        "PlayCover" => ("PlayTools", None),
        _ => ("ADB", None),
    };
    let controller_type = match hint {
        Some(hint) => select(
            resolver,
            "controller",
            &[(default, hint), ("ADB", "")],
            default,
        )?,
        None if matches!(kind.as_str(), "Generic" | "Waydroid") => select(
            resolver,
            "controller",
            &[
                ("ADB", ""),
                ("MaaFw", "Linux, dedicated Wayland display with Wlr"),
            ],
            default,
        )?,
        None => default.to_owned(),
    };
    let mut controller = Map::new();
    insert!(controller, "type" => controller_type);
    if controller["type"] == "MaaFw" {
        insert!(controller,
            "control_unit" => "Linux",
            "wayland_display" => @if_some override_value(resolver, "Wayland display", "auto")?,
        );
    } else if !matches!(kind.as_str(), "Waydroid" | "MuMu" | "LDPlayer") {
        if kind == "Generic" {
            insert!(controller, "adb_path" => @if_some override_value(resolver, "adb path", "adb")?);
        }
        let default = if device.contains_key("avd_name") {
            "emulator-5554"
        } else {
            "auto"
        };
        let address = override_value(resolver, "address to connect", default)?;
        let target = if kind == "AVD" {
            &mut device
        } else {
            &mut controller
        };
        insert!(*target, "address" => @if_some address);
    }
    let advanced = confirm(resolver, "setup advanced options", false)?;
    if advanced {
        if kind == "Waydroid" {
            insert!(device, "adb_path" => @if_some override_value(resolver, "adb path", "adb")?);
        }
        controller_options(resolver, &kind, &mut controller)?;
    }
    if controller["type"] != default || controller.len() > 1 {
        insert!(device, "controller" => controller);
    }
    Ok((device.into(), advanced))
}

fn controller_options(
    resolver: &mut Resolver<'_>,
    kind: &str,
    controller: &mut Map<String, Value>,
) -> Result<()> {
    if controller["type"] == "MaaFw" {
        if kind == "Generic"
            && confirm(
                resolver,
                "move the mouse away before taking screenshots",
                false,
            )?
        {
            insert!(*controller, "target_is_pc" => true);
        }
        return Ok(());
    }
    if controller["type"] == "PlayTools" {
        let mode = select(
            resolver,
            "screencap mode",
            &[
                ("Default", ""),
                ("BGR", ""),
                ("SCK", "ScreenCaptureKit of macOS"),
            ],
            "Default",
        )?;
        if mode != "Default" {
            insert!(*controller, "screencap_mode" => mode);
        }
        return Ok(());
    }
    if controller["type"] != "ModAVD" {
        let mut modes = vec![
            ("ADB", "most compatible but slow"),
            ("MiniTouch", "faster but may not work on some devices"),
            (
                "MaaTouch",
                "rewrite of MiniTouch, fast and compatible with most devices",
            ),
        ];
        if controller["type"] == "MuMu" {
            modes.push(("MuMu", "native touch input"));
        }
        let default = if kind == "LDPlayer" {
            "MiniTouch"
        } else {
            "MaaTouch"
        };
        let mode = select(resolver, "touch mode", &modes, default)?;
        if mode != default {
            insert!(*controller, "touch_mode" => mode);
        }
    }
    let lite = "enable ADB Lite (a lightweight ADB implementation)";
    if confirm(resolver, lite, false)? {
        insert!(*controller, "adb_lite" => true);
    }
    if matches!(kind, "Generic" | "MuMuPro" | "Androws" | "Waydroid") {
        let config = "configuration name to connect (auto for most cases)";
        insert!(*controller, "config" => @if_some override_value(resolver, config, "auto")?);
    }
    Ok(())
}

fn profile(resolver: &mut Resolver<'_>) -> Result<Value> {
    let client = select(
        resolver,
        "game client",
        &[
            ("Official", "Simplified Chinese"),
            ("Bilibili", "Simplified Chinese"),
            ("txwy", "Traditional Chinese"),
            ("YoStarEN", "English"),
            ("YoStarJP", "Japanese"),
            ("YoStarKR", "Korean"),
        ],
        "Official",
    )?;
    let (device, advanced) = device(resolver)?;
    let mut profile = object!("version" => 2, "client_type" => client, "device" => device);
    if !advanced {
        return Ok(profile);
    }

    let pause = confirm(resolver, "deploy operator with pause", false)?;
    let engine =
        "inference engine, cpu or a GPU like webgpu:0 (make sure your MAA Core supports it)";
    let engine = override_value(resolver, engine, "auto")?;
    let user_resource = confirm(
        resolver,
        "load custom resource from user configuration directory",
        false,
    )?;
    insert!(
        profile,
        "behavior" => object!("deployment_with_pause" => pause),
        "advanced" => object!(
            "inference_engine" => @if_some engine,
            "user_resource" => user_resource,
        ),
    );
    Ok(profile)
}

/// Returns a task file of config v1, which cannot be used with a new profile.
fn find_v1_task(dir: &Path) -> Result<Option<PathBuf>> {
    if !dir.exists() {
        return Ok(None);
    }
    for entry in dir.read_dir()? {
        let path = entry?.path();
        // An invalid file did not work before either.
        let is_v1 = Filetype::is_valid_file(&path)
            && read_version(&path).is_ok_and(|version| !is_v2(&version))
            && TaskConfigTemplate::from_file(&path).is_ok();
        if is_v1 {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

pub fn init(
    cx: &AppContext,
    name: Option<&Path>,
    filetype: Option<Filetype>,
    force: bool,
) -> Result<()> {
    let name = name.unwrap_or_else(|| Path::new("default"));
    let filetype = filetype.unwrap_or(Filetype::Toml);
    let profile_dir = join!(cx.dirs().config(), "profiles");
    let dest = join!(&profile_dir, &name; filetype.to_str());

    // check if profiles with same name already exists
    let mut tobe_removed = Vec::new();

    for ext in super::SUPPORTED_EXTENSION.iter() {
        let path = dest.with_extension(ext);
        if path.exists() {
            if force {
                if path != dest {
                    tobe_removed.push(path);
                }
            } else {
                bail!(
                    "profile `{}` already exists or use another name to create a new profile or use --force to overwrite the existing profile.",
                    name.display()
                );
            }
        }
    }

    // Without the default profile, these tasks run with the defaults of config v1.
    if dest.file_stem() == Some("default".as_ref())
        && !force
        && let Some(task) = find_v1_task(&cx.dirs().config().join("tasks"))?
    {
        bail!(
            "The task file {} uses config v1 and would not run with the new default profile. \
             Convert your task files with `maa migrate v1 task` and use --force, or choose another \
             name for the profile with --name.",
            task.display()
        );
    }

    let profile = profile(&mut cx.resolver())?;
    std::fs::create_dir_all(&profile_dir)?;
    filetype.write(&dest, &profile)?;

    // remove same name profiles
    for path in tobe_removed {
        std::fs::remove_file(path)?;
    }

    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod test {
    use maa_config::profile::Profile;
    use serde::Deserialize;
    use serde_json::json;

    use super::*;

    fn interactive(answers: &str) -> Result<Value> {
        profile(&mut Resolver::io(&mut answers.as_bytes(), &mut Vec::new()))
    }

    /// Checks the answers, and that maa-cli can load the profile.
    #[track_caller]
    fn assert_profile(answers: &str, expected: Value) {
        let profile = interactive(answers).unwrap();
        Profile::deserialize(&profile).unwrap();
        assert_eq!(profile, expected);
    }

    #[test]
    fn defaults() -> Result<()> {
        let expected = json!({
            "version": 2,
            "client_type": "Official",
            "device": {"type": "Generic"},
        });
        assert_eq!(profile(&mut Resolver::batch())?, expected);
        assert_profile(&"\n".repeat(6), expected);
        assert_profile(
            &("\n".repeat(5) + "y\n" + &"\n".repeat(6)),
            json!({
                "version": 2,
                "client_type": "Official",
                "device": {"type": "Generic"},
                "behavior": {"deployment_with_pause": false},
                "advanced": {"user_resource": false},
            }),
        );
        Ok(())
    }

    #[test]
    fn answers() {
        assert_profile(
            "1\n3\nMaaFw\nwayland-1\nn\n",
            json!({
                "version": 2, "client_type": "Official",
                "device": {"type": "Waydroid", "controller": {
                    "type": "MaaFw", "control_unit": "Linux", "wayland_display": "wayland-1",
                }},
            }),
        );
        for (choice, kind, touch) in [(7, "MuMu", "MaaTouch"), (8, "LDPlayer", "MiniTouch")] {
            assert_profile(
                &format!("1\n{choice}\n~/Emulator\n2\n\nn\n"),
                json!({
                    "version": 2,
                    "client_type": "Official",
                    "device": {"type": kind, "path": "~/Emulator", "index": 2},
                }),
            );
            assert_profile(
                &format!("1\n{choice}\n~/Emulator\n\nADB\ny\n{touch}\ny\nn\n\nn\n"),
                json!({
                    "version": 2,
                    "client_type": "Official",
                    "device": {
                        "type": kind,
                        "path": "~/Emulator",
                        "controller": {"type": "ADB", "adb_lite": true},
                    },
                    "behavior": {"deployment_with_pause": false},
                    "advanced": {"user_resource": false},
                }),
            );
        }
        assert_profile(
            "1\n6\ndemo\n~/sdk\nADB\nemulator-5582\ny\nMiniTouch\ny\nn\n\nn\n",
            json!({
                "version": 2,
                "client_type": "Official",
                "device": {
                    "type": "AVD",
                    "avd_name": "demo",
                    "sdk_path": "~/sdk",
                    "address": "emulator-5582",
                    "controller": {"type": "ADB", "touch_mode": "MiniTouch", "adb_lite": true},
                },
                "behavior": {"deployment_with_pause": false},
                "advanced": {"user_resource": false},
            }),
        );
        assert_profile(
            "4\n5\nADB\n/local/adb\n127.0.0.1:5555\ny\n1\ny\nCustom\ny\nwebgpu:0\ny\n",
            json!({
                "version": 2,
                "client_type": "YoStarEN",
                "device": {
                    "type": "Generic",
                    "controller": {
                        "type": "ADB",
                        "adb_path": "/local/adb",
                        "address": "127.0.0.1:5555",
                        "touch_mode": "ADB",
                        "adb_lite": true,
                        "config": "Custom",
                    },
                },
                "behavior": {"deployment_with_pause": true},
                "advanced": {"inference_engine": "webgpu:0", "user_resource": true},
            }),
        );
        assert_profile(
            "1\n2\n127.0.0.1:1717\ny\n3\nn\ncpu\nn\n",
            json!({
                "version": 2,
                "client_type": "Official",
                "device": {
                    "type": "PlayCover",
                    "controller": {
                        "type": "PlayTools",
                        "address": "127.0.0.1:1717",
                        "screencap_mode": "SCK",
                    },
                },
                "behavior": {"deployment_with_pause": false},
                "advanced": {"inference_engine": "cpu", "user_resource": false},
            }),
        );
        assert_profile(
            "2\n3\n\nn\n",
            json!({
                "version": 2,
                "client_type": "Bilibili",
                "device": {"type": "Waydroid"},
            }),
        );
    }

    #[test]
    fn test_init() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let cx = AppContext::for_test_at(tmp.path());
        let profile_dir = cx.dirs().config().join("profiles");
        let name = Path::new("__test__");

        // First time init
        init(&cx, Some(name), None, false)?;
        assert!(profile_dir.join("__test__.toml").exists());

        // Second time init, same name
        assert!(init(&cx, Some(name), None, false).is_err());

        // Force write with a different format.
        init(&cx, Some(name), Some(Filetype::Json), true)?;
        assert!(profile_dir.join("__test__.json").exists());
        assert!(!profile_dir.join("__test__.toml").exists());

        Ok(())
    }

    #[test]
    fn default_profile_does_not_break_v1_tasks() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let cx = AppContext::for_test_at(tmp.path());
        let tasks = cx.dirs().config().join("tasks");
        std::fs::create_dir_all(&tasks)?;
        std::fs::write(tasks.join("new.toml"), "version = 2")?;
        std::fs::write(tasks.join("notes.txt"), "")?;
        std::fs::write(tasks.join("broken.toml"), "?")?;
        std::fs::write(tasks.join("other.json"), "{}")?;
        assert_eq!(find_v1_task(&tasks)?, None);

        std::fs::write(tasks.join("old.toml"), "tasks = []")?;
        for name in [None, Some(Path::new("default.toml"))] {
            let error = init(&cx, name, None, false).unwrap_err().to_string();
            assert!(error.contains("old.toml uses config v1"), "{error}");
        }
        init(&cx, Some(Path::new("other")), None, false)?;
        init(&cx, None, None, true)
    }
}
