use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use maa_json_ext::{Value, insert, object};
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
    default_index: usize,
) -> Result<String> {
    let choices = choices.iter().map(|&(value, hint)| {
        let choice = Choice::new(value.to_owned());
        if hint.is_empty() {
            choice
        } else {
            choice.with_description(hint)
        }
    });
    Ok(Select::<String>::new(choices)
        .and_then(|question| question.with_default_index(default_index))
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

fn device(resolver: &mut Resolver<'_>) -> Result<Value> {
    let kind = select(
        resolver,
        "device type",
        &[
            ("MuMuPro", "macOS"),
            ("PlayCover", "macOS"),
            ("Waydroid", "Linux"),
            ("Androws", "Windows, Tencent Androws emulator"),
            ("ADB", ""),
            ("AVD", "Android Emulator or ModAVD"),
            ("MuMu", "Windows"),
            ("LDPlayer", "Windows"),
        ],
        5,
    )?;
    let mut device = object!("type" => kind.as_str());
    if kind == "ADB" {
        insert!(device, "adb_path" => @if_some override_value(resolver, "adb path", "adb")?);
    }
    if matches!(kind.as_str(), "MuMu" | "LDPlayer") {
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
        let extras = confirm(resolver, "enable fast screenshots", true)?;
        insert!(device, "path" => path, "index" => index, "extras" => extras);
        return Ok(device);
    }
    if kind == "AVD" {
        insert!(device,
            "avd_name" => @if_some override_value(resolver, "AVD name to start and stop", "none")?,
            "sdk_path" => @if_some override_value(resolver, "Android SDK directory", "auto")?,
            "extras" => @if_some override_value(resolver, "directory containing extras/ of ModAVDExtras", "none")?,
        );
    }
    // The address of Waydroid is only known while it is running.
    if kind != "Waydroid" {
        let default = if device["avd_name"].is_string() {
            "emulator-5554"
        } else {
            "auto"
        };
        let address = override_value(resolver, "address to connect", default)?;
        insert!(device, "address" => @if_some address);
    }
    Ok(device)
}

/// Asks for the options of a device that have a suitable default.
fn device_options(resolver: &mut Resolver<'_>, device: &mut Value) -> Result<()> {
    if device["type"] == "PlayCover" {
        let mode = select(
            resolver,
            "screencap mode",
            &[
                ("Default", ""),
                ("BGR", ""),
                ("SCK", "ScreenCaptureKit of macOS"),
            ],
            1,
        )?;
        insert!(*device, "screencap_mode" => mode);
        return Ok(());
    }
    let lite = "enable ADB Lite (a lightweight ADB implementation)";
    if device["type"] == "MuMu" || device["type"] == "LDPlayer" {
        return Ok(());
    }
    if device["type"] == "AVD" {
        insert!(*device, "adb_lite" => confirm(resolver, lite, false)?);
        return Ok(());
    }
    let touch_mode = select(
        resolver,
        "touch mode",
        &[
            ("ADB", "most compatible but slow"),
            ("MiniTouch", "faster but may not work on some devices"),
            (
                "MaaTouch",
                "rewrite of MiniTouch, fast and compatible with most devices",
            ),
            (
                "MaaFwAdb",
                "use MaaFramework ADB controller for emulator extras support",
            ),
        ],
        3,
    )?;
    let config = "configuration name to connect (auto for most cases)";
    insert!(
        *device,
        "touch_mode" => touch_mode,
        "adb_lite" => confirm(resolver, lite, false)?,
        "config" => @if_some override_value(resolver, config, "auto")?,
    );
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
        1,
    )?;
    let mut device = device(resolver)?;
    let mut profile = object!("version" => 2, "client_type" => client);
    if !confirm(resolver, "setup advanced options", false)? {
        insert!(profile, "device" => device);
        return Ok(profile);
    }

    device_options(resolver, &mut device)?;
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
        "device" => device,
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
            "device": {"type": "ADB"},
        });
        assert_eq!(profile(&mut Resolver::batch())?, expected);
        assert_profile(&"\n".repeat(5), expected);
        assert_profile(
            &("\n".repeat(4) + "y\n" + &"\n".repeat(6)),
            json!({
                "version": 2,
                "client_type": "Official",
                "device": {
                    "type": "ADB",
                    "touch_mode": "MaaTouch",
                    "adb_lite": false,
                },
                "behavior": {"deployment_with_pause": false},
                "advanced": {"user_resource": false},
            }),
        );
        Ok(())
    }

    #[test]
    fn answers() {
        for (choice, kind) in [(7, "MuMu"), (8, "LDPlayer")] {
            assert_profile(
                &format!("1\n{choice}\n~/Emulator\n2\n\nn\n"),
                json!({
                    "version":2,"client_type":"Official","device":{"type":kind,"path":"~/Emulator","index":2,"extras":true}
                }),
            );
            assert_profile(
                &format!("1\n{choice}\n~/Emulator\n\nn\ny\nn\n\nn\n"),
                json!({
                    "version":2,"client_type":"Official",
                    "device":{"type":kind,"path":"~/Emulator","index":0,"extras":false},
                    "behavior":{"deployment_with_pause":false},
                    "advanced":{"user_resource":false}
                }),
            );
        }
        assert_profile(
            "1\n6\ndemo\n~/sdk\n~/modavd\nemulator-5582\ny\ny\nn\n\nn\n",
            json!({
                "version": 2,
                "client_type": "Official",
                "device": {
                    "type": "AVD",
                    "avd_name": "demo",
                    "sdk_path": "~/sdk",
                    "extras": "~/modavd",
                    "address": "emulator-5582",
                    "adb_lite": true,
                },
                "behavior": {"deployment_with_pause": false},
                "advanced": {"user_resource": false},
            }),
        );
        assert_profile(
            "4\n5\n/local/adb\n127.0.0.1:5555\ny\n1\ny\nCustom\ny\nwebgpu:0\ny\n",
            json!({
                "version": 2,
                "client_type": "YoStarEN",
                "device": {
                    "type": "ADB",
                    "adb_path": "/local/adb",
                    "address": "127.0.0.1:5555",
                    "touch_mode": "ADB",
                    "adb_lite": true,
                    "config": "Custom",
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
                    "address": "127.0.0.1:1717",
                    "screencap_mode": "SCK",
                },
                "behavior": {"deployment_with_pause": false},
                "advanced": {"inference_engine": "cpu", "user_resource": false},
            }),
        );
        assert_profile(
            "2\n3\nn\n",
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
