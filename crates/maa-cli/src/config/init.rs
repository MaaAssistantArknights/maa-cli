use std::path::Path;

use anyhow::{Context, Result, bail};
use maa_json_ext::{Value, insert, object};
use maa_question::{Choice, Confirm, Inquiry, Resolver, Select};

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

fn connection(resolver: &mut Resolver<'_>) -> Result<Value> {
    let preset = select(
        resolver,
        "connection preset",
        &[
            ("MuMuPro", ""),
            ("PlayCover", "macOS"),
            ("Waydroid", "Linux"),
            ("Androws", "Windows, Tencent Androws emulator"),
            ("ADB", ""),
        ],
        5,
    )?;
    let adb_path = if preset == "ADB" {
        override_value(resolver, "adb path", "adb")?
    } else {
        None
    };
    Ok(object!(
        "preset" => preset,
        "adb_path" => @if_some adb_path,
        "address" => @if_some override_value(resolver, "address to connect", "auto")?,
        "config" => @if_some override_value(resolver, "configuration name to connect (auto for most cases)", "auto")?,
    ))
}

fn instance_options(resolver: &mut Resolver<'_>) -> Result<Value> {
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
                "MacPlayTools",
                "this if and only if you are connecting to PlayCover",
            ),
            (
                "MaaFwAdb",
                "use MaaFramework ADB controller for emulator extras support",
            ),
        ],
        3,
    )?;
    Ok(object!(
        "touch_mode" => touch_mode,
        "deployment_with_pause" => confirm(resolver, "deploy operator with pause", false)?,
        "adb_lite_enabled" => confirm(resolver, "enable ADB Lite (a lightweight ADB implementation)", false)?,
        "kill_adb_on_exit" => confirm(resolver, "kill ADB server on exit", false)?,
    ))
}

fn resource(resolver: &mut Resolver<'_>) -> Result<Value> {
    let global = select(
        resolver,
        "global resource to load",
        &[
            (
                "None",
                "no global resource needed by Official and BiliBili client",
            ),
            ("YoStarJP", "resource for Japanese client"),
            ("YoStarKR", "resource for Korean client"),
            ("YoStarEN", "resource for English client"),
            ("txwy", "resource for Traditional Chinese client"),
        ],
        1,
    )?;
    let platform = select(
        resolver,
        "platform different resource to load",
        &[
            (
                "None",
                "no platform different resource needed by Android client",
            ),
            (
                "iOS",
                "resource for PlayCover which run iOS client on macOS",
            ),
        ],
        1,
    )?;
    let user = confirm(
        resolver,
        "load custom resource from user configuration directory",
        false,
    )?;
    Ok(object!(
        "user_resource" => user,
        "global_resource" => @if_some (global != "None").then_some(global),
        "platform_diff_resource" => @if_some (platform != "None").then_some(platform),
    ))
}

fn static_options(resolver: &mut Resolver<'_>) -> Result<Value> {
    let cpu_ocr = confirm(resolver, "use CPU for OCR", true)?;
    let mut options = object!("cpu_ocr" => cpu_ocr);
    if !cpu_ocr {
        let gpu_ocr = Inquiry::<String>::new()
            .with_description("GPU device ID or selector like webgpu:0 for OCR (make sure your MAA Core supports GPU OCR)")
            .resolve(resolver)?;
        insert!(options, "gpu_ocr" => gpu_ocr);
    }
    Ok(options)
}

fn profile(resolver: &mut Resolver<'_>) -> Result<Value> {
    let mut profile = object!();
    if confirm(resolver, "setup connection", true)? {
        insert!(profile, "connection" => connection(resolver)?);
    }
    if confirm(resolver, "setup instance options", true)? {
        insert!(profile, "instance_options" => instance_options(resolver)?);
    }
    if confirm(
        resolver,
        "setup resource configurations (don't setup it for most cases)",
        false,
    )? {
        insert!(profile, "resource" => resource(resolver)?);
    }
    if confirm(
        resolver,
        "setup static options (for hardware acceleration)",
        false,
    )? {
        insert!(profile, "static_options" => static_options(resolver)?);
    }
    Ok(profile)
}

impl crate::App {
    pub(crate) fn init(
        &self,
        name: Option<&Path>,
        filetype: Option<super::Filetype>,
        force: bool,
    ) -> Result<()> {
        let name = name.unwrap_or_else(|| Path::new("default"));
        let filetype = filetype.unwrap_or(super::Filetype::Json);
        let profile_dir = join!(self.dirs().config(), "profiles");
        let dest = join!(&profile_dir, &name; filetype.to_str());

        // check if profiles with same name already exists
        let mut tobe_removed = Vec::new();

        if profile_dir.exists() {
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
        } else {
            std::fs::create_dir_all(&profile_dir)?;
        }

        filetype.write(&dest, &profile(&mut self.resolver())?)?;

        // remove same name profiles
        for path in tobe_removed {
            std::fs::remove_file(path)?;
        }

        Ok(())
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod test {
    use super::{super::Filetype, *};

    fn interactive(answers: &str) -> Result<Value> {
        profile(&mut Resolver::io(&mut answers.as_bytes(), &mut Vec::new()))
    }

    #[test]
    fn defaults_match_batch() -> Result<()> {
        let expected = serde_json::json!({
            "connection": {"preset": "ADB"},
            "instance_options": {
                "touch_mode": "MaaTouch",
                "deployment_with_pause": false,
                "adb_lite_enabled": false,
                "kill_adb_on_exit": false
            }
        });
        assert_eq!(profile(&mut Resolver::batch())?, expected);
        assert_eq!(interactive(&"\n".repeat(12))?, expected);
        assert_eq!(interactive("n\nn\nn\nn\n")?, serde_json::json!({}));
        Ok(())
    }

    #[test]
    fn playcover_skips_adb_and_cpu_skips_gpu() -> Result<()> {
        let answers = "y\n2\n127.0.0.1:1717\nauto\nn\ny\n1\n2\nn\ny\ny\n";
        assert_eq!(
            interactive(answers)?,
            serde_json::json!({
                "connection": {"preset": "PlayCover", "address": "127.0.0.1:1717"},
                "resource": {"user_resource": false, "platform_diff_resource": "iOS"},
                "static_options": {"cpu_ocr": true}
            })
        );
        Ok(())
    }

    #[test]
    fn custom_adb_and_gpu_settings() -> Result<()> {
        let answers = "y\n5\n/local/adb\n127.0.0.1:5555\nCustom\nn\ny\n4\n1\ny\ny\nn\nwebgpu:0\n";
        assert_eq!(
            interactive(answers)?,
            serde_json::json!({
                "connection": {"preset": "ADB", "adb_path": "/local/adb", "address": "127.0.0.1:5555", "config": "Custom"},
                "resource": {"user_resource": true, "global_resource": "YoStarEN"},
                "static_options": {"cpu_ocr": false, "gpu_ocr": "webgpu:0"}
            })
        );
        Ok(())
    }

    #[test]
    fn test_init() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let app = crate::App::for_test_at(tmp.path());
        let profile_dir = app.dirs().config().join("profiles");
        let name = Path::new("__test__");

        // First time init
        app.init(Some(name), None, false)?;
        assert!(profile_dir.join("__test__.json").exists());

        // Second time init, same name
        assert!(app.init(Some(name), None, false).is_err());

        // Force write with a different format.
        app.init(Some(name), Some(Filetype::Toml), true)?;
        assert!(profile_dir.join("__test__.toml").exists());
        assert!(!profile_dir.join("__test__.json").exists());

        Ok(())
    }
}
