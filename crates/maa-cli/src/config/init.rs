//! Templates of new profiles.

use anyhow::{Result, bail};

use super::find_config_file;
use crate::context::AppContext;

/// The settings that do not depend on the device, with a mark where those of the device belong.
const COMMON: &str = include_str!("../../../../examples/profiles/common.toml");
const DEVICE: &str = "# {device}";

/// The types of devices, named as in a profile.
#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum Device {
    /// Native Arknights PC client on Windows
    #[value(name = "Win32")]
    Win32,
    /// MuMu on Windows
    #[value(name = "MuMu")]
    MuMu,
    /// LDPlayer on Windows
    #[value(name = "LDPlayer")]
    LdPlayer,
    /// Tencent Androws on Windows
    #[value(name = "Androws")]
    Androws,
    /// MuMu on macOS
    #[value(name = "MuMuPro")]
    MuMuPro,
    /// PlayCover on macOS
    #[value(name = "PlayCover")]
    PlayCover,
    /// Waydroid on Linux
    #[value(name = "Waydroid")]
    Waydroid,
    /// Android Emulator or ModAVD
    #[value(name = "AVD")]
    Avd,
    /// Any other device that is connected through ADB
    #[value(name = "Generic")]
    Generic,
}

impl Device {
    fn template(self) -> String {
        let device = match self {
            Self::Win32 => include_str!("../../../../examples/profiles/Win32.toml"),
            Self::MuMu => include_str!("../../../../examples/profiles/MuMu.toml"),
            Self::LdPlayer => include_str!("../../../../examples/profiles/LDPlayer.toml"),
            Self::Androws => include_str!("../../../../examples/profiles/Androws.toml"),
            Self::MuMuPro => include_str!("../../../../examples/profiles/MuMuPro.toml"),
            Self::PlayCover => include_str!("../../../../examples/profiles/PlayCover.toml"),
            Self::Waydroid => include_str!("../../../../examples/profiles/Waydroid.toml"),
            Self::Avd => include_str!("../../../../examples/profiles/AVD.toml"),
            Self::Generic => include_str!("../../../../examples/profiles/Generic.toml"),
        };
        COMMON.replace(DEVICE, device.trim_end())
    }
}

/// Creates a profile from the template of the device.
pub fn init(cx: &AppContext, device: Device, name: &str) -> Result<()> {
    let dir = cx.dirs().config().join("profiles");
    let path = dir.join(name);
    if let Some(path) = find_config_file(&path) {
        bail!(
            "The profile {} already exists, remove it or choose another name with `--name`",
            path.display()
        );
    }
    let path = path.with_extension("toml");
    std::fs::create_dir_all(dir)?;
    maa_atomic_fs::write(&path, device.template())?;
    eprintln!("Created {}", path.display());
    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use clap::ValueEnum;
    use maa_config::profile::Profile;

    use super::*;

    #[test]
    fn templates() {
        let parse = |profile: &str| match toml::from_str::<Profile>(profile) {
            Ok(profile) => profile,
            Err(error) => panic!("{error}:\n{profile}"),
        };
        for &device in Device::value_variants() {
            let name = device.to_possible_value().unwrap();
            let template = device.template();
            // What is not commented out is the default.
            let minimal = format!("version = 2\ndevice.type = '{}'", name.get_name());
            assert_eq!(parse(&template), parse(&minimal));

            let is_setting = |line: &str| {
                let key = line.split_once(" = ").map(|(key, _)| key);
                key.is_some_and(|key| key.chars().all(|c| c.is_ascii_lowercase() || c == '_'))
            };
            let uncommented = template.lines().map(|line| match line.strip_prefix("# ") {
                Some(setting) if is_setting(setting) => setting,
                _ => line,
            });
            let uncommented: Vec<_> = uncommented.collect();
            parse(&uncommented.join("\n"));
        }
    }
}
