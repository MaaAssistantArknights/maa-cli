use std::{
    borrow::Cow,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use log::{debug, info, warn};
use maa_core::Assistant;
use maa_types::{InstanceOptionKey, StaticOptionKey, TouchMode};
use serde::Deserialize;

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Default, Clone)]
pub struct AsstConfig {
    pub connection: ConnectionConfig,
    pub resource: ResourceConfig,
    pub static_options: StaticOptions,
    pub instance_options: InstanceOptions,
    pub behavior: BehaviorConfig,
}

impl AsstConfig {
    pub fn new(
        connection: ConnectionConfig,
        mut resource: ResourceConfig,
        static_options: StaticOptions,
        mut instance_options: InstanceOptions,
        behavior: BehaviorConfig,
    ) -> Self {
        if matches!(connection.preset, Preset::PlayCover) {
            info!("Detected connection with PlayTools");
            instance_options.force_playtools();
            resource.use_platform_diff_resource("iOS");
        } else if matches!(connection.preset, Preset::Win32) {
            info!("Detected native Windows client connection");
            resource.use_platform_diff_resource("PC");
        }

        Self {
            connection,
            resource,
            static_options,
            instance_options,
            behavior,
        }
    }
}

impl<'de> Deserialize<'de> for AsstConfig {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct AsstConfigHelper {
            #[serde(default)]
            connection: ConnectionConfig,
            #[serde(default)]
            resource: ResourceConfig,
            #[serde(default)]
            static_options: StaticOptions,
            #[serde(default)]
            instance_options: InstanceOptions,
            #[serde(default)]
            behavior: BehaviorConfig,
        }

        let config = AsstConfigHelper::deserialize(deserializer)?;

        Ok(AsstConfig::new(
            config.connection,
            config.resource,
            config.static_options,
            config.instance_options,
            config.behavior,
        ))
    }
}

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Deserialize, Clone, Default)]
pub struct ConnectionConfig {
    #[serde(default, alias = "type")]
    pub(super) preset: Preset,
    #[serde(default)]
    pub(super) adb_path: Option<String>,
    #[serde(default, alias = "device")]
    pub(super) address: Option<String>,
    #[serde(default)]
    pub(super) config: Option<String>,
    #[serde(default)]
    pub(super) window_title: Option<String>,
    #[serde(default)]
    pub(super) window_process_id: Option<u32>,
    #[serde(default)]
    pub(super) window_executable: Option<PathBuf>,
    #[serde(default)]
    pub(super) screencap_method: Option<u64>,
    #[serde(default)]
    pub(super) mouse_method: Option<u64>,
    #[serde(default)]
    pub(super) keyboard_method: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowSelector<'a> {
    pub title: &'a str,
    pub process_id: Option<u32>,
    pub executable: Option<&'a Path>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Win32ConnectArgs<'a> {
    pub selector: WindowSelector<'a>,
    pub screencap_method: u64,
    pub mouse_method: u64,
    pub keyboard_method: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionArgs<'a> {
    Adb {
        adb_path: Cow<'static, str>,
        address: Cow<'a, str>,
        config: &'a str,
    },
    Win32(Win32ConnectArgs<'a>),
}

impl ConnectionConfig {
    pub fn preset(&self) -> Preset {
        self.preset
    }

    pub fn set_address(&mut self, address: impl Into<String>) -> &mut Self {
        self.address = Some(address.into());
        self
    }

    pub fn win32_args(&self) -> Result<Win32ConnectArgs<'_>> {
        let title = self
            .window_title
            .as_deref()
            .filter(|title| !title.is_empty())
            .context("Win32 connection requires a non-empty window_title")?;
        Ok(Win32ConnectArgs {
            selector: WindowSelector {
                title,
                process_id: self.window_process_id,
                executable: self.window_executable.as_deref(),
            },
            screencap_method: self.screencap_method.unwrap_or(2),
            mouse_method: self.mouse_method.unwrap_or(32),
            keyboard_method: self.keyboard_method.unwrap_or(2),
        })
    }

    pub fn connection_args(&self) -> Result<ConnectionArgs<'_>> {
        if matches!(self.preset, Preset::Win32) {
            Ok(ConnectionArgs::Win32(self.win32_args()?))
        } else {
            let (adb_path, address, config) = self.connect_args();
            Ok(ConnectionArgs::Adb {
                adb_path,
                address,
                config,
            })
        }
    }

    pub fn connect_args(&self) -> (Cow<'static, str>, Cow<'_, str>, &str) {
        let adb_path: Cow<'static, str> = self
            .adb_path
            .as_deref()
            .map(|s| Cow::Owned(s.to_owned()))
            .unwrap_or_else(|| self.preset.default_adb_path());
        let config = self
            .config
            .as_deref()
            .unwrap_or_else(|| self.preset.default_config());

        let address = if matches!(self.preset, Preset::Waydroid) {
            if let Some(config_address) = self.address.as_deref() {
                warn!(
                    "Ignoring configured address {config_address}. Using Waydroid runtime-managed address instead."
                );
            }
            debug!(
                "Waydroid preset: using runtime-managed ADB address; user-configured address will be ignored."
            );
            Cow::Borrowed("waydroid")
        } else {
            self.address
                .as_deref()
                .map(Cow::Borrowed)
                .unwrap_or_else(|| self.preset.default_address(adb_path.as_ref()))
        };

        debug!(
            "Connecting to {address} with config {config} via {}",
            if matches!(self.preset, Preset::PlayCover) {
                "PlayTools"
            } else {
                adb_path.as_ref()
            }
        );

        (adb_path, address, config)
    }
}

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Default, Clone, Copy)]
pub enum Preset {
    MuMuPro,
    PlayCover,
    Waydroid,
    Androws,
    Win32,
    #[default]
    Adb,
}

impl<'de> Deserialize<'de> for Preset {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct PresetVisitor;

        impl serde::de::Visitor<'_> for PresetVisitor {
            type Value = Preset;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a connection preset name")
            }

            fn visit_str<E>(self, value: &str) -> std::result::Result<Preset, E>
            where
                E: serde::de::Error,
            {
                match value {
                    "MuMuPro" => Ok(Preset::MuMuPro),
                    "PlayCover" | "PlayTools" => Ok(Preset::PlayCover),
                    "ADB" | "Adb" | "adb" => Ok(Preset::Adb),
                    "Waydroid" | "waydroid" => Ok(Preset::Waydroid),
                    "Androws" | "androws" => Ok(Preset::Androws),
                    "Win32" | "win32" | "PC" | "pc" => Ok(Preset::Win32),
                    _ => {
                        warn!("Unknown connection preset: {value}, ignoring");
                        Ok(Preset::Adb)
                    }
                }
            }
        }

        deserializer.deserialize_str(PresetVisitor)
    }
}

impl Preset {
    fn default_adb_path(self) -> Cow<'static, str> {
        match self {
            Preset::MuMuPro => Cow::Borrowed(
                "/Applications/MuMuPlayer.app/Contents/MacOS/MuMuEmulator.app/Contents/MacOS/tools/adb",
            ),
            Preset::PlayCover => Cow::Borrowed(""),
            Preset::Waydroid | Preset::Adb => Cow::Borrowed("adb"),
            Preset::Androws => {
                #[cfg(windows)]
                if let Some(path) = get_androws_adb_path() {
                    return Cow::Owned(path);
                }
                Cow::Borrowed("adb")
            }
            Preset::Win32 => Cow::Borrowed(""),
        }
    }

    fn default_address(self, adb_path: &str) -> Cow<'static, str> {
        match self {
            Preset::MuMuPro => "127.0.0.1:16384".into(),
            Preset::PlayCover => "127.0.0.1:1717".into(),
            Preset::Androws => "127.0.0.1:5555".into(),
            Preset::Waydroid => "waydroid".into(),
            Preset::Adb => std::process::Command::new(adb_path)
                .arg("devices")
                .output()
                .ok()
                .and_then(|output| String::from_utf8(output.stdout).ok())
                .and_then(parse_adb_devices)
                .map(Cow::Owned)
                .unwrap_or_else(|| {
                    warn!("Failed to detect device address, using emulator-5554");
                    "emulator-5554".into()
                }),
            Preset::Win32 => "".into(),
        }
    }

    fn default_config(self) -> &'static str {
        match self {
            Preset::Waydroid => "Waydroid",
            Preset::Androws => "Androws",
            // May be preset specific in the future
            Preset::MuMuPro | Preset::PlayCover | Preset::Adb | Preset::Win32 => {
                config_based_on_os()
            }
        }
    }
}

fn parse_adb_devices(output: impl AsRef<str>) -> Option<String> {
    let mut lines = output.as_ref().lines().skip(1);
    for line in lines.by_ref() {
        if line.ends_with("device") {
            let mut parts = line.split_whitespace();
            if let Some(address) = parts.next() {
                info!("Detected online device: {address}");
                return Some(address.to_owned());
            }
        }
    }

    None
}

fn config_based_on_os() -> &'static str {
    if cfg!(target_os = "macos") {
        "CompatMac"
    } else if cfg!(target_os = "linux") {
        "CompatPOSIXShell"
    } else {
        "General"
    }
}

/// Build the expected ADB path from Androws install path and version.
///
/// Returns the path string if the adb.exe file exists at the expected location, otherwise None.
#[cfg(windows)]
fn build_androws_adb_path(install_path: &str, version: &str) -> Option<String> {
    let adb_path = std::path::Path::new(install_path)
        .join("Application")
        .join(version)
        .join("adb.exe");
    if adb_path.exists() {
        adb_path.to_str().map(str::to_owned)
    } else {
        warn!(
            "Androws adb not found at expected path: {}",
            adb_path.display()
        );
        None
    }
}

/// Detect the ADB path for Androws emulator from Windows Registry.
///
/// Androws runs as an elevated process, so its path cannot be obtained via process inspection.
/// Registry layout:
/// - `HKLM\SOFTWARE\Tencent\Androws`         → `InstallPath` (e.g. `C:\Program Files\Androws`)
/// - `HKLM\SOFTWARE\Tencent\Androws\Androws` → `Version`     (e.g. `1.2.3.4`)
/// - adb path: `{InstallPath}\Application\{Version}\adb.exe`
#[cfg(windows)]
fn get_androws_adb_path() -> Option<String> {
    let hklm = winreg::HKLM;

    let install_key = hklm.open_subkey(r"SOFTWARE\Tencent\Androws").ok()?;
    let install_path: String = install_key.get_value("InstallPath").ok()?;

    let app_key = hklm.open_subkey(r"SOFTWARE\Tencent\Androws\Androws").ok()?;
    let version: String = app_key.get_value("Version").ok()?;

    build_androws_adb_path(&install_path, &version)
}

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Clone)]
pub struct ResourceConfig {
    /// Resources used by global arknights client, e.g. `YostarEN`
    global_resource: Option<PathBuf>,
    /// Resources used by platform diff, subdirectories of `resource_base_dirs`, e.g.
    /// `platform_diff/iOS`
    platform_diff_resource: Option<PathBuf>,
    /// Whether to load resources from user config directory, when enabled, the
    /// `MAA_CONFIG_DIR/resource` will be appended to `resource_base_dirs` as the last element
    user_resource: bool,
    /// Resource base directories, a list of directories containing resource directories
    /// Not deserialized from config file
    resource_base_dirs: Vec<PathBuf>,
}

impl<'de> Deserialize<'de> for ResourceConfig {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct ResourceConfigHelper {
            #[serde(default)]
            global_resource: Option<PathBuf>,
            #[serde(default)]
            platform_diff_resource: Option<PathBuf>,
            #[serde(default)]
            user_resource: bool,
        }

        let helper = ResourceConfigHelper::deserialize(deserializer)?;

        let mut resource_base_dirs = default_resource_base_dirs();

        if helper.user_resource {
            push_user_resource(&mut resource_base_dirs);
        }

        Ok(Self {
            resource_base_dirs,
            global_resource: helper.global_resource,
            platform_diff_resource: helper.platform_diff_resource,
            user_resource: helper.user_resource,
        })
    }
}

impl Default for ResourceConfig {
    fn default() -> Self {
        Self {
            resource_base_dirs: default_resource_base_dirs(),
            global_resource: None,
            platform_diff_resource: None,
            user_resource: false,
        }
    }
}

fn default_resource_base_dirs() -> Vec<PathBuf> {
    let mut resource_dirs = Vec::new();

    if let Some(resource_dir) = maa_dirs::find_resource() {
        debug!("Found resource directory: {}", resource_dir.display());
        resource_dirs.push(resource_dir.into_owned());
    } else {
        warn!("Resource directory not found!")
    }

    for path in crate::installer::resource::resource_dirs() {
        resource_dirs.push_if_exists(path);
    }

    resource_dirs
}

impl ResourceConfig {
    pub fn use_user_resource(&mut self) -> &mut Self {
        if !self.user_resource {
            self.user_resource = true;
            push_user_resource(&mut self.resource_base_dirs);
        }
        self
    }

    pub fn use_global_resource(&mut self, resource: impl Into<PathBuf>) -> &mut Self {
        match self.global_resource.as_ref() {
            Some(global_resource) => {
                warn!(
                    "Global resource {} already set, ignoring {}",
                    global_resource.display(),
                    resource.into().display(),
                );
            }
            None => {
                let resource = resource.into();
                info!("Using global resource: {}", resource.display());
                self.global_resource = Some(resource);
            }
        }
        self
    }

    pub fn use_platform_diff_resource(&mut self, resource: impl Into<PathBuf>) -> &mut Self {
        match self.platform_diff_resource.as_ref() {
            Some(platform_diff_resource) => {
                warn!(
                    "Platform diff resource {} already set, ignoring {}",
                    platform_diff_resource.display(),
                    resource.into().display(),
                );
            }
            None => {
                // should not push to resource_base_dirs as this is not a base resource directory
                let resource = resource.into();
                info!("Using platform diff resource: {}", resource.display());
                self.platform_diff_resource = Some(resource);
            }
        }
        self
    }

    /// Get base resource directories
    pub fn base_dirs(&self) -> &Vec<PathBuf> {
        &self.resource_base_dirs
    }

    /// Get all resource directories, including global and platform diff resources
    pub fn resource_dirs(&self) -> Vec<PathBuf> {
        let base_dirs = self.base_dirs();
        let mut resource_dirs = base_dirs.clone();
        if let Some(global_resource) = self.global_resource.as_ref() {
            let global_resource_dir = join!("global", global_resource, "resource");
            let full_paths = maa_dirs::global_path(base_dirs, global_resource_dir);
            if full_paths.is_empty() {
                warn!("Global resource {} not found", global_resource.display(),);
            } else {
                resource_dirs.extend(full_paths);
            }
        }
        if let Some(platform_diff_resource) = self.platform_diff_resource.as_ref() {
            let platform_diff_resource_dir =
                join!("platform_diff", platform_diff_resource, "resource");
            let full_paths = maa_dirs::global_path(base_dirs, platform_diff_resource_dir);
            if full_paths.is_empty() {
                warn!(
                    "Platform diff resource {} not found",
                    platform_diff_resource.display(),
                );
            } else {
                resource_dirs.extend(full_paths);
            }
        }

        resource_dirs
    }

    pub fn load(&self) -> Result<()> {
        let resource_dirs = self.resource_dirs();
        if resource_dirs.is_empty() {
            anyhow::bail!("No valid resource directory found");
        }

        for resource_dir in resource_dirs {
            migrate_legacy_hot_update_tasks_json(&resource_dir)?;
            debug!("Loading resource from {}", resource_dir.display());
            Assistant::load_resource(resource_dir.parent().unwrap())?;
        }

        Ok(())
    }
}

fn migrate_legacy_hot_update_tasks_json(resource_dir: &Path) -> Result<()> {
    migrate_legacy_tasks_json(resource_dir, maa_dirs::hot_update_resource())
}

fn migrate_legacy_tasks_json(resource_dir: &Path, hot_update_root: &Path) -> Result<()> {
    if !resource_dir.starts_with(hot_update_root) {
        return Ok(());
    }

    let old = resource_dir.join("tasks.json");
    if !old.is_file() {
        return Ok(());
    }

    let new_dir = resource_dir.join("tasks");
    let new = new_dir.join("tasks.json");
    if new.exists() {
        return Ok(());
    }

    if !new_dir.exists() {
        fs::create_dir_all(&new_dir)?;
    } else if !new_dir.is_dir() {
        bail!("Expected {} to be a directory", new_dir.display());
    }

    maa_atomic_fs::copy(&old, &new)
        .with_context(|| format!("Failed to copy {} to {}", old.display(), new.display()))?;

    Ok(())
}
fn push_user_resource(resource_dirs: &mut Vec<PathBuf>) -> &mut Vec<PathBuf> {
    push_resource(resource_dirs, maa_dirs::config().join("resource"))
}

fn push_resource(resource_dirs: &mut Vec<PathBuf>, dir: impl Into<PathBuf>) -> &mut Vec<PathBuf> {
    let dir = dir.into();
    if dir.exists() {
        resource_dirs.push(dir);
    } else {
        warn!("Resource directory {} not found, ignoring", dir.display(),);
    }

    resource_dirs
}

trait PushIfExists {
    fn push_if_exists(&mut self, dir: PathBuf);
}

impl PushIfExists for Vec<PathBuf> {
    fn push_if_exists(&mut self, dir: PathBuf) {
        if dir.exists() {
            self.push(dir);
        } else {
            warn!("Resource directory {} not found, ignoring", dir.display(),);
        }
    }
}

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Deserialize, Default, Clone)]
pub struct StaticOptions {
    #[serde(default)]
    pub(super) cpu_ocr: Option<bool>,
    #[serde(default)]
    pub(super) gpu_ocr: Option<GpuOcr>,
}

/// GPU for OCR, either a device ID or a MaaCore device selector like `webgpu:0`
#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Deserialize, Clone)]
#[serde(untagged)]
pub(super) enum GpuOcr {
    Id(u32),
    Selector(String),
}

impl std::fmt::Display for GpuOcr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Id(id) => write!(f, "{id}"),
            Self::Selector(selector) => f.write_str(selector),
        }
    }
}

impl StaticOptions {
    pub fn apply(&self) -> Result<()> {
        match (self.cpu_ocr, &self.gpu_ocr) {
            (cpu_ocr, Some(gpu_id)) => {
                if cpu_ocr.is_some_and(|cpu_ocr| cpu_ocr) {
                    warn!("Both CPU OCR and GPU OCR are enabled, CPU OCR will be ignored");
                }
                debug!("Using GPU OCR with GPU ID {gpu_id}");
                Assistant::set_static_option(StaticOptionKey::GpuOCR, gpu_id.to_string())
                    .with_context(|| format!("Failed to enable GPU OCR with GPU ID {gpu_id}"))?;
            }
            (Some(cpu_ocr), None) if cpu_ocr => {
                debug!("Using CPU OCR");
                Assistant::set_static_option(StaticOptionKey::CpuOCR, true)
                    .context("Failed to enable CPU OCR")?;
            }
            (..) => {}
        };

        Ok(())
    }
}

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Deserialize, Default, Clone)]
pub struct InstanceOptions {
    #[serde(default)]
    pub(super) touch_mode: Option<TouchMode>,
    pub(super) deployment_with_pause: Option<bool>,
    pub(super) adb_lite_enabled: Option<bool>,
    pub(super) kill_adb_on_exit: Option<bool>,
}

impl InstanceOptions {
    fn force_playtools(&mut self) -> &mut Self {
        match self.touch_mode {
            Some(touch_mode) if !matches!(touch_mode, TouchMode::MacPlayTools) => {
                warn!("Connect with PlayTools force touch mode to MacPlayTools");
                self.touch_mode = Some(TouchMode::MacPlayTools);
            }
            None => {
                info!("Connect with PlayTools set touch mode to MacPlayTools automatically");
                self.touch_mode = Some(TouchMode::MacPlayTools);
            }
            _ => {}
        }

        self
    }

    pub fn apply_to(&self, asst: &Assistant) -> Result<()> {
        if let Some(touch_mode) = self.touch_mode {
            debug!("Setting touch mode to {touch_mode}");
            asst.set_instance_option(InstanceOptionKey::TouchMode, touch_mode)
                .with_context(|| format!("Failed to set touch mode to {touch_mode}"))?;
        }
        if let Some(deployment_with_pause) = self.deployment_with_pause {
            debug!("Setting deployment with pause to {deployment_with_pause}");
            asst.set_instance_option(
                InstanceOptionKey::DeploymentWithPause,
                deployment_with_pause,
            )
            .context("Failed to set deployment with pause")?;
        }
        if let Some(adb_lite_enabled) = self.adb_lite_enabled {
            debug!("Setting adb lite enabled to {adb_lite_enabled}");
            asst.set_instance_option(InstanceOptionKey::AdbLiteEnabled, adb_lite_enabled)
                .context("Failed to set adb lite enabled")?;
        }
        if let Some(kill_adb_on_exit) = self.kill_adb_on_exit {
            debug!("Setting kill adb on exit to {kill_adb_on_exit}");
            asst.set_instance_option(InstanceOptionKey::KillAdbOnExit, kill_adb_on_exit)
                .context("Failed to set kill adb on exit")?;
        }
        Ok(())
    }
}

fn default_true() -> bool {
    true
}

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Deserialize, Clone)]
pub struct BehaviorConfig {
    #[serde(default = "default_true")]
    pub auto_reconnect: bool,
}

impl Default for BehaviorConfig {
    fn default() -> Self {
        Self {
            auto_reconnect: true,
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::sync::LazyLock;

    use super::*;
    use crate::assert_matches;

    #[test]
    fn selected_source_loads_hot_update_overlay() {
        // These unwraps construct isolated test fixtures, not user paths.
        if std::env::var_os("MAA_MIRROR_DIRS_CHILD").is_some() {
            let dirs = default_resource_base_dirs();
            let git = std::env::var_os("MAA_EXPECT_GIT_DIRS").is_some();
            let git_dir = maa_dirs::maa_resource().join("resource");
            let patch_dir = maa_dirs::hot_update_resource().to_path_buf();
            assert_eq!(
                dirs.contains(
                    &maa_dirs::data()
                        .join("MirrorChyan")
                        .join("MaaResource")
                        .join("resource")
                ),
                !git
            );
            assert_eq!(dirs.contains(&git_dir), git);
            assert!(dirs.contains(&patch_dir));
            let selected = if git {
                git_dir
            } else {
                maa_dirs::data().join("MirrorChyan/MaaResource/resource")
            };
            assert!(
                dirs.iter().position(|path| path == &selected).unwrap()
                    < dirs.iter().position(|path| path == &patch_dir).unwrap()
            );
            return;
        }
        for (config, git) in [
            (
                "[resource.source]\ntype = 'mirrorchyan'\ncdk = false\n",
                false,
            ),
            ("[resource.source]\ntype = 'git'\n", true),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            std::fs::write(tmp.path().join("cli.toml"), config).unwrap();
            for path in [
                "data/MaaResource/resource",
                "data/MirrorChyan/MaaResource/resource",
                "cache/resource",
            ] {
                std::fs::create_dir_all(tmp.path().join(path)).unwrap();
            }
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "config::asst::tests::selected_source_loads_hot_update_overlay",
                    "--nocapture",
                ])
                .env("MAA_MIRROR_DIRS_CHILD", "1")
                .envs(git.then_some(("MAA_EXPECT_GIT_DIRS", "1")))
                .env("MAA_CONFIG_DIR", tmp.path())
                .env("MAA_DATA_DIR", tmp.path().join("data"))
                .env("MAA_CACHE_DIR", tmp.path().join("cache"))
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }

    static USER_RESOURCE_DIR: LazyLock<PathBuf> = LazyLock::new(|| {
        let user_resource_dir = maa_dirs::config().join("resource");
        if !user_resource_dir.exists() {
            std::fs::create_dir_all(&user_resource_dir).unwrap();
        }
        user_resource_dir
    });

    mod serde {
        use serde_test::{Token, assert_de_tokens};

        use super::*;

        #[test]
        #[ignore = "attempt to create a directory in user space"]
        fn deserialize_example() {
            let user_resource_dir = USER_RESOURCE_DIR.clone();

            let config: AsstConfig = toml::from_str(
                &std::fs::read_to_string("./config_examples/profiles/default.toml").unwrap(),
            )
            .unwrap();

            assert_eq!(config, AsstConfig {
                connection: ConnectionConfig {
                    preset: Preset::Adb,
                    adb_path: Some(String::from("adb")),
                    address: Some(String::from("emulator-5554")),
                    config: Some(String::from("CompatMac")),
                    ..Default::default()
                },
                resource: ResourceConfig {
                    resource_base_dirs: {
                        let mut base_dirs = default_resource_base_dirs();
                        base_dirs.push(user_resource_dir);
                        base_dirs
                    },
                    global_resource: Some(PathBuf::from("YoStarEN")),
                    platform_diff_resource: Some(PathBuf::from("iOS")),
                    user_resource: true,
                },
                static_options: StaticOptions {
                    cpu_ocr: Some(false),
                    gpu_ocr: Some(GpuOcr::Id(1)),
                },
                instance_options: InstanceOptions {
                    touch_mode: Some(TouchMode::MaaTouch),
                    deployment_with_pause: Some(false),
                    adb_lite_enabled: Some(false),
                    kill_adb_on_exit: Some(false),
                },
                behavior: BehaviorConfig::default(),
            });
        }

        #[test]
        fn connection_config() {
            assert_de_tokens(&ConnectionConfig::default(), &[
                Token::Map { len: Some(0) },
                Token::MapEnd,
            ]);

            assert_de_tokens(
                &ConnectionConfig {
                    preset: Preset::Adb,
                    ..Default::default()
                },
                &[
                    Token::Map { len: Some(1) },
                    Token::Str("type"),
                    Token::Str("ADB"),
                    Token::MapEnd,
                ],
            );

            assert_de_tokens(
                &ConnectionConfig {
                    preset: Preset::Adb,
                    ..Default::default()
                },
                &[
                    Token::Map { len: Some(1) },
                    Token::Str("preset"),
                    Token::Str("ADB"),
                    Token::MapEnd,
                ],
            );

            assert_de_tokens(
                &ConnectionConfig {
                    preset: Preset::MuMuPro,
                    ..Default::default()
                },
                &[
                    Token::Map { len: Some(4) },
                    Token::Str("preset"),
                    Token::Str("MuMuPro"),
                    Token::MapEnd,
                ],
            );

            assert_de_tokens(
                &ConnectionConfig {
                    preset: Preset::Adb,
                    adb_path: Some(String::from("/path/to/adb")),
                    address: Some(String::from("127.0.0.1:5555")),
                    config: Some(String::from("SomeConfig")),
                    ..Default::default()
                },
                &[
                    Token::Map { len: Some(4) },
                    Token::Str("type"),
                    Token::Str("ADB"),
                    Token::Str("adb_path"),
                    Token::Some,
                    Token::Str("/path/to/adb"),
                    Token::Str("device"),
                    Token::Some,
                    Token::Str("127.0.0.1:5555"),
                    Token::Str("config"),
                    Token::Some,
                    Token::Str("SomeConfig"),
                    Token::MapEnd,
                ],
            );
        }

        #[test]
        #[ignore = "attempt to create a directory in user space"]
        fn resource_config() {
            assert_de_tokens(
                &ResourceConfig {
                    resource_base_dirs: default_resource_base_dirs(),
                    global_resource: None,
                    platform_diff_resource: None,
                    user_resource: false,
                },
                &[Token::Map { len: Some(0) }, Token::MapEnd],
            );

            let user_resource_dir = USER_RESOURCE_DIR.clone();

            assert_de_tokens(
                &ResourceConfig {
                    resource_base_dirs: {
                        let mut base_dirs = default_resource_base_dirs();
                        base_dirs.push(user_resource_dir);
                        base_dirs
                    },
                    global_resource: Some(PathBuf::from("YoStarEN")),
                    platform_diff_resource: Some(PathBuf::from("iOS")),
                    user_resource: true,
                },
                &[
                    Token::Map { len: Some(4) },
                    Token::Str("global_resource"),
                    Token::Some,
                    Token::Str("YoStarEN"),
                    Token::Str("platform_diff_resource"),
                    Token::Some,
                    Token::Str("iOS"),
                    Token::Str("user_resource"),
                    Token::Bool(true),
                    Token::MapEnd,
                ],
            );
        }

        #[test]
        fn static_options() {
            assert_de_tokens(
                &StaticOptions {
                    cpu_ocr: None,
                    gpu_ocr: None,
                },
                &[Token::Map { len: Some(0) }, Token::MapEnd],
            );

            assert_de_tokens(
                &StaticOptions {
                    cpu_ocr: Some(false),
                    gpu_ocr: Some(GpuOcr::Id(1)),
                },
                &[
                    Token::Map { len: Some(2) },
                    Token::Str("cpu_ocr"),
                    Token::Some,
                    Token::Bool(false),
                    Token::Str("gpu_ocr"),
                    Token::Some,
                    Token::U32(1),
                    Token::MapEnd,
                ],
            );

            assert_de_tokens(
                &StaticOptions {
                    cpu_ocr: None,
                    gpu_ocr: Some(GpuOcr::Selector("webgpu:0".to_owned())),
                },
                &[
                    Token::Map { len: Some(1) },
                    Token::Str("gpu_ocr"),
                    Token::Some,
                    Token::Str("webgpu:0"),
                    Token::MapEnd,
                ],
            );
        }

        #[test]
        fn instance_options() {
            assert_de_tokens(
                &InstanceOptions {
                    touch_mode: None,
                    deployment_with_pause: None,
                    adb_lite_enabled: None,
                    kill_adb_on_exit: None,
                },
                &[Token::Map { len: Some(0) }, Token::MapEnd],
            );

            assert_de_tokens(
                &InstanceOptions {
                    touch_mode: Some(TouchMode::Adb),
                    deployment_with_pause: Some(false),
                    adb_lite_enabled: Some(false),
                    kill_adb_on_exit: Some(false),
                },
                &[
                    Token::Map { len: Some(4) },
                    Token::Str("touch_mode"),
                    Token::Some,
                    Token::UnitVariant {
                        name: "TouchMode",
                        variant: "ADB",
                    },
                    Token::Str("deployment_with_pause"),
                    Token::Some,
                    Token::Bool(false),
                    Token::Str("adb_lite_enabled"),
                    Token::Some,
                    Token::Bool(false),
                    Token::Str("kill_adb_on_exit"),
                    Token::Some,
                    Token::Bool(false),
                    Token::MapEnd,
                ],
            );
        }

        #[test]
        fn preset() {
            assert_de_tokens(&Preset::Adb, &[Token::Str("ADB")]);
            assert_de_tokens(&Preset::Adb, &[Token::Str("Adb")]);
            assert_de_tokens(&Preset::Adb, &[Token::Str("adb")]);

            assert_de_tokens(&Preset::MuMuPro, &[Token::Str("MuMuPro")]);
            assert_de_tokens(&Preset::Waydroid, &[Token::Str("Waydroid")]);
            assert_de_tokens(&Preset::Waydroid, &[Token::Str("waydroid")]);
            assert_de_tokens(&Preset::Androws, &[Token::Str("Androws")]);
            assert_de_tokens(&Preset::Androws, &[Token::Str("androws")]);
        }

        #[test]
        fn asst_config() {
            assert_de_tokens(
                &AsstConfig {
                    connection: ConnectionConfig::default(),
                    resource: ResourceConfig {
                        resource_base_dirs: default_resource_base_dirs(),
                        global_resource: None,
                        platform_diff_resource: None,
                        user_resource: false,
                    },
                    static_options: StaticOptions {
                        cpu_ocr: None,
                        gpu_ocr: None,
                    },
                    instance_options: InstanceOptions {
                        touch_mode: None,
                        deployment_with_pause: None,
                        adb_lite_enabled: None,
                        kill_adb_on_exit: None,
                    },
                    behavior: BehaviorConfig::default(),
                },
                &[Token::Map { len: Some(0) }, Token::MapEnd],
            );

            // Auto load iOS resource and set touch mode to MacPlayTools
            assert_de_tokens(
                &AsstConfig {
                    connection: ConnectionConfig {
                        preset: Preset::PlayCover,
                        ..Default::default()
                    },
                    resource: ResourceConfig {
                        platform_diff_resource: Some(PathBuf::from("iOS")),
                        ..Default::default()
                    },
                    static_options: Default::default(),
                    instance_options: InstanceOptions {
                        touch_mode: Some(TouchMode::MacPlayTools),
                        ..Default::default()
                    },
                    behavior: BehaviorConfig::default(),
                },
                &[
                    Token::Map { len: Some(1) },
                    Token::Str("connection"),
                    Token::Map { len: Some(1) },
                    Token::Str("type"),
                    Token::Str("PlayTools"),
                    Token::MapEnd,
                    Token::MapEnd,
                ],
            );
        }

        #[test]
        fn win32_automatically_loads_pc_platform_resources() {
            let config: AsstConfig = toml::from_str(
                r#"
                    [connection]
                    preset = "Win32"
                    window_title = "Arknights"
                "#,
            )
            .unwrap();

            assert_eq!(
                config.resource.platform_diff_resource,
                Some(PathBuf::from("PC"))
            );
        }
    }

    mod connection_config {
        use super::*;

        #[test]
        fn schema_declares_win32_connection_fields() {
            let schema: serde_json::Value =
                serde_json::from_str(include_str!("../../schemas/asst.schema.json")).unwrap();
            let connection = &schema["properties"]["connection"]["properties"];
            let presets = connection["preset"]["enum"].as_array().unwrap();
            assert!(presets.iter().any(|value| value == "Win32"));
            assert_eq!(connection["window_title"]["type"], "string");
            assert_eq!(connection["window_process_id"]["type"], "integer");
            assert_eq!(connection["window_executable"]["format"], "path");
            assert_eq!(connection["screencap_method"]["default"], 2);
            assert_eq!(connection["mouse_method"]["default"], 32);
            assert_eq!(connection["keyboard_method"]["default"], 2);
        }

        #[test]
        fn parses_win32_window_selector_and_method_defaults() {
            let config: ConnectionConfig = toml::from_str(
                r#"
                    preset = "Win32"
                    window_title = "Arknights"
                    window_process_id = 4242
                    window_executable = "C:\\Games\\Arknights.exe"
                "#,
            )
            .unwrap();

            assert_eq!(config.preset(), Preset::Win32);
            let args = config.win32_args().unwrap();
            assert_eq!(args.selector.title, "Arknights");
            assert_eq!(args.selector.process_id, Some(4242));
            assert_eq!(
                args.selector.executable,
                Some(Path::new(r"C:\Games\Arknights.exe"))
            );
            assert_eq!(args.screencap_method, 2);
            assert_eq!(args.mouse_method, 32);
            assert_eq!(args.keyboard_method, 2);
        }

        #[test]
        fn win32_requires_an_exact_window_title() {
            let config: ConnectionConfig = toml::from_str(
                r#"
                    preset = "Win32"
                    window_executable = "C:\\Games\\Arknights.exe"
                "#,
            )
            .unwrap();

            assert!(
                config
                    .win32_args()
                    .unwrap_err()
                    .to_string()
                    .contains("window_title")
            );
        }

        #[test]
        fn win32_accepts_explicit_control_methods() {
            let config: ConnectionConfig = toml::from_str(
                r#"
                    preset = "Win32"
                    window_title = "Arknights"
                    screencap_method = 4
                    mouse_method = 8
                    keyboard_method = 16
                "#,
            )
            .unwrap();

            let args = config.win32_args().unwrap();
            assert_eq!(args.screencap_method, 4);
            assert_eq!(args.mouse_method, 8);
            assert_eq!(args.keyboard_method, 16);
        }

        #[test]
        fn win32_connection_args_never_construct_an_adb_request() {
            let config: ConnectionConfig = toml::from_str(
                r#"
                    preset = "Win32"
                    window_title = "Arknights"
                "#,
            )
            .unwrap();

            assert!(matches!(
                config.connection_args().unwrap(),
                ConnectionArgs::Win32(_)
            ));
        }

        #[test]
        fn default() {
            assert_matches!(ConnectionConfig::default(), ConnectionConfig {
                preset: Preset::Adb,
                adb_path: None,
                address: None,
                config: None,
                window_title: None,
                window_process_id: None,
                window_executable: None,
                screencap_method: None,
                mouse_method: None,
                keyboard_method: None,
            });
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn preset() {
            assert_eq!(ConnectionConfig::default().preset(), Preset::Adb);

            assert_eq!(
                ConnectionConfig {
                    preset: Preset::MuMuPro,
                    ..Default::default()
                }
                .preset(),
                Preset::MuMuPro
            );
        }

        #[test]
        fn set_address() {
            let mut config = ConnectionConfig::default();
            assert_eq!(config.address, None);
            assert_eq!(
                config.set_address("127.0.0.1:12345").address,
                Some("127.0.0.1:12345".to_owned())
            );
        }

        #[test]
        fn connect_args() {
            fn args_eq(
                args: (Cow<str>, Cow<str>, &str),
                (adb_path, address, config): (&str, &str, &str),
            ) {
                assert_eq!(args.0, adb_path);
                assert_eq!(args.1, address);
                assert_eq!(args.2, config);
            }

            // check if a adb device is connected
            let device = std::process::Command::new("adb")
                .arg("devices")
                .output()
                .ok()
                .and_then(|output| String::from_utf8(output.stdout).ok())
                .and_then(parse_adb_devices)
                .map_or_else(|| "emulator-5554".into(), Cow::Owned);

            args_eq(
                ConnectionConfig::default().connect_args(),
                ("adb", &device, config_based_on_os()),
            );

            args_eq(
                ConnectionConfig {
                    preset: Preset::MuMuPro,
                    adb_path: None,
                    address: None,
                    config: None,
                    ..Default::default()
                }
                .connect_args(),
                (
                    "/Applications/MuMuPlayer.app/Contents/MacOS/MuMuEmulator.app/Contents/MacOS/tools/adb",
                    "127.0.0.1:16384",
                    config_based_on_os(),
                ),
            );

            args_eq(
                ConnectionConfig {
                    preset: Preset::PlayCover,
                    adb_path: None,
                    address: None,
                    config: None,
                    ..Default::default()
                }
                .connect_args(),
                ("", "127.0.0.1:1717", config_based_on_os()),
            );

            args_eq(
                ConnectionConfig {
                    preset: Preset::Waydroid,
                    adb_path: None,
                    address: None,
                    config: None,
                    ..Default::default()
                }
                .connect_args(),
                ("adb", "waydroid", "Waydroid"),
            );

            args_eq(
                ConnectionConfig {
                    preset: Preset::Waydroid,
                    adb_path: None,
                    address: Some("127.0.0.1:11111".to_owned()),
                    config: None,
                    ..Default::default()
                }
                .connect_args(),
                ("adb", "waydroid", "Waydroid"),
            );

            args_eq(
                ConnectionConfig {
                    preset: Preset::Androws,
                    adb_path: None,
                    address: None,
                    config: None,
                    ..Default::default()
                }
                .connect_args(),
                (
                    Preset::Androws.default_adb_path().as_ref(),
                    "127.0.0.1:5555",
                    "Androws",
                ),
            );

            args_eq(
                ConnectionConfig {
                    preset: Preset::Adb,
                    adb_path: Some("/path/to/adb".to_owned()),
                    address: Some("127.0.0.1:11111".to_owned()),
                    config: Some("SomeConfig".to_owned()),
                    ..Default::default()
                }
                .connect_args(),
                ("/path/to/adb", "127.0.0.1:11111", "SomeConfig"),
            );
        }

        #[test]
        fn test_parse_adb_devices() {
            assert_eq!(
                parse_adb_devices("List of devices attached\nemulator-5554\tdevice\n"),
                Some("emulator-5554".to_owned())
            );

            assert_eq!(
                parse_adb_devices("List of devices attached\nemulator-5554\toffline\n"),
                None
            );

            assert_eq!(parse_adb_devices("List of devices attached\n"), None);
        }

        #[test]
        fn test_default_config() {
            #[cfg(target_os = "macos")]
            assert_eq!(config_based_on_os(), "CompatMac");

            #[cfg(target_os = "linux")]
            assert_eq!(config_based_on_os(), "CompatPOSIXShell");

            #[cfg(not(any(target_os = "macos", target_os = "linux")))]
            assert_eq!(config_based_on_os(), "General");
        }

        #[cfg(windows)]
        #[test]
        fn build_androws_adb_path_nonexistent() {
            // A path that does not exist should return None and emit a warning.
            let result = build_androws_adb_path(r"C:\NonExistentAndrowsInstall", "0.0.0.0");
            assert_eq!(result, None);
        }

        #[cfg(windows)]
        #[test]
        fn build_androws_adb_path_existing() {
            // Create a temporary directory tree that mimics the Androws layout and
            // place a dummy adb.exe there, then verify the function returns it.
            let tmp = std::env::temp_dir().join("maa_cli_test_androws");
            let adb_dir = tmp.join("Application").join("1.2.3.4");
            std::fs::create_dir_all(&adb_dir).unwrap();
            let adb_exe = adb_dir.join("adb.exe");
            std::fs::write(&adb_exe, b"").unwrap();

            let result = build_androws_adb_path(tmp.to_str().unwrap(), "1.2.3.4");
            assert_eq!(result, adb_exe.to_str().map(str::to_owned));

            // cleanup
            let _ = std::fs::remove_dir_all(&tmp);
        }
    }

    mod resource_config {
        use std::{env::temp_dir, fs, path::Path};

        use super::*;
        use crate::dirs::Ensure;

        #[test]
        fn default() {
            assert_eq!(ResourceConfig::default(), ResourceConfig {
                resource_base_dirs: default_resource_base_dirs(),
                global_resource: None,
                platform_diff_resource: None,
                user_resource: false,
            });
        }

        #[test]
        #[ignore = "attempt to create a directory in user space"]
        fn use_user_resource() {
            let user_resource_dir = USER_RESOURCE_DIR.clone();

            assert_eq!(
                *ResourceConfig::default().use_user_resource(),
                ResourceConfig {
                    resource_base_dirs: {
                        let mut base_dirs = default_resource_base_dirs();
                        base_dirs.push(user_resource_dir);
                        base_dirs
                    },
                    global_resource: None,
                    platform_diff_resource: None,
                    user_resource: true,
                }
            );
        }

        #[test]
        fn use_global_resource() {
            assert_eq!(
                *ResourceConfig::default().use_global_resource("YoStarEN"),
                ResourceConfig {
                    resource_base_dirs: default_resource_base_dirs(),
                    global_resource: Some(PathBuf::from("YoStarEN")),
                    platform_diff_resource: None,
                    user_resource: false,
                }
            );

            assert_eq!(
                *ResourceConfig::default()
                    .use_global_resource("YoStarEN")
                    .use_global_resource("YostarJP"),
                ResourceConfig {
                    resource_base_dirs: default_resource_base_dirs(),
                    global_resource: Some(PathBuf::from("YoStarEN")),
                    platform_diff_resource: None,
                    user_resource: false,
                }
            );
        }

        #[test]
        fn use_platform_diff_resource() {
            assert_matches!(
                ResourceConfig::default().use_platform_diff_resource("iOS"),
                ResourceConfig {
                    platform_diff_resource: Some(path),
                    ..
                } if path == Path::new("iOS")
            );

            assert_matches!(
                ResourceConfig {
                    platform_diff_resource: Some(PathBuf::from("iOS")),
                    ..Default::default()
                }.use_platform_diff_resource("Other"),
                ResourceConfig {
                    platform_diff_resource: Some(path),
                    ..
                } if path == Path::new("iOS")
            );
        }

        #[test]
        fn base_dirs() {
            assert_eq!(
                *ResourceConfig {
                    resource_base_dirs: vec![PathBuf::from("resource")],
                    ..Default::default()
                }
                .base_dirs(),
                [PathBuf::from("resource")]
            );
        }

        #[test]
        fn test_push_resource() {
            let test_root = temp_dir().join("push_resource");

            let resource_dir = test_root.join("resource");
            let unexists_resource_dir = test_root.join("unexists_resource");

            resource_dir.ensure().unwrap();

            assert_eq!(
                push_resource(&mut Vec::new(), resource_dir.clone()),
                std::slice::from_ref(&resource_dir)
            );

            assert_eq!(
                push_resource(&mut Vec::new(), unexists_resource_dir.clone()),
                &Vec::<PathBuf>::new()
            );

            fs::remove_dir_all(test_root).unwrap();
        }

        #[test]
        fn resource_dir() {
            let test_root = temp_dir().join("resource_config");
            let resource_dir = test_root.join("resource");
            let yostar_en_dir = resource_dir
                .join("global")
                .join("YoStarEN")
                .join("resource");
            let ios_dir = resource_dir
                .join("platform_diff")
                .join("iOS")
                .join("resource");

            yostar_en_dir.ensure().unwrap();
            ios_dir.ensure().unwrap();

            assert_eq!(
                ResourceConfig {
                    resource_base_dirs: vec![resource_dir.clone()],
                    ..Default::default()
                }
                .resource_dirs(),
                std::slice::from_ref(&resource_dir)
            );

            assert_eq!(
                ResourceConfig {
                    resource_base_dirs: vec![resource_dir.clone()],
                    global_resource: Some(PathBuf::from("YoStarEN")),
                    ..Default::default()
                }
                .resource_dirs(),
                [resource_dir.clone(), yostar_en_dir.clone()]
            );

            assert_eq!(
                ResourceConfig {
                    resource_base_dirs: vec![resource_dir.clone()],
                    global_resource: Some(PathBuf::from("NotExists")),
                    ..Default::default()
                }
                .resource_dirs(),
                std::slice::from_ref(&resource_dir)
            );

            assert_eq!(
                ResourceConfig {
                    resource_base_dirs: vec![resource_dir.clone()],
                    platform_diff_resource: Some(PathBuf::from("iOS")),
                    ..Default::default()
                }
                .resource_dirs(),
                [resource_dir.clone(), ios_dir.clone()]
            );

            assert_eq!(
                ResourceConfig {
                    resource_base_dirs: vec![resource_dir.clone()],
                    platform_diff_resource: Some(PathBuf::from("NotExists")),
                    ..Default::default()
                }
                .resource_dirs(),
                std::slice::from_ref(&resource_dir)
            );

            fs::remove_dir_all(test_root).unwrap();
        }

        #[test]
        fn migrate_legacy_tasks_json_for_hot_update_resource() {
            let test_root = temp_dir().join("migrate_legacy_tasks_json_for_hot_update_resource");
            let hot_update_root = test_root.join("hot_update");
            let resource_dir = hot_update_root.join("resource");
            let old_tasks_json = resource_dir.join("tasks.json");
            let new_tasks_json = resource_dir.join("tasks").join("tasks.json");

            resource_dir.ensure().unwrap();
            fs::write(&old_tasks_json, r#"{"foo":"bar"}"#).unwrap();

            super::migrate_legacy_tasks_json(&resource_dir, &hot_update_root).unwrap();

            assert_eq!(
                fs::read_to_string(&new_tasks_json).unwrap(),
                r#"{"foo":"bar"}"#
            );

            fs::remove_dir_all(test_root).unwrap();
        }

        #[test]
        fn migrate_legacy_tasks_json_is_noop_without_legacy_file() {
            let test_root =
                temp_dir().join("migrate_legacy_tasks_json_is_noop_without_legacy_file");
            let hot_update_root = test_root.join("hot_update");
            let resource_dir = hot_update_root.join("resource");
            let new_tasks_json = resource_dir.join("tasks").join("tasks.json");

            resource_dir.ensure().unwrap();

            super::migrate_legacy_tasks_json(&resource_dir, &hot_update_root).unwrap();

            assert!(!new_tasks_json.exists());

            fs::remove_dir_all(test_root).unwrap();
        }

        #[test]
        fn migrate_legacy_tasks_json_preserves_existing_new_file() {
            let test_root =
                temp_dir().join("migrate_legacy_tasks_json_preserves_existing_new_file");
            let hot_update_root = test_root.join("hot_update");
            let resource_dir = hot_update_root.join("resource");
            let old_tasks_json = resource_dir.join("tasks.json");
            let new_tasks_json = resource_dir.join("tasks").join("tasks.json");

            resource_dir.join("tasks").ensure().unwrap();
            fs::write(&old_tasks_json, r#"{"foo":"old"}"#).unwrap();
            fs::write(&new_tasks_json, r#"{"foo":"new"}"#).unwrap();

            super::migrate_legacy_tasks_json(&resource_dir, &hot_update_root).unwrap();

            assert_eq!(
                fs::read_to_string(&new_tasks_json).unwrap(),
                r#"{"foo":"new"}"#
            );

            fs::remove_dir_all(test_root).unwrap();
        }

        #[test]
        fn migrate_legacy_tasks_json_for_nested_hot_update_resource() {
            let test_root =
                temp_dir().join("migrate_legacy_tasks_json_for_nested_hot_update_resource");
            let hot_update_root = test_root.join("hot_update");
            let resource_dir = hot_update_root
                .join("resource")
                .join("global")
                .join("YoStarJP")
                .join("resource");
            let old_tasks_json = resource_dir.join("tasks.json");
            let new_tasks_json = resource_dir.join("tasks").join("tasks.json");

            resource_dir.ensure().unwrap();
            fs::write(&old_tasks_json, r#"{"foo":{"bar":1}}"#).unwrap();

            super::migrate_legacy_tasks_json(&resource_dir, &hot_update_root).unwrap();

            assert_eq!(
                fs::read_to_string(&new_tasks_json).unwrap(),
                r#"{"foo":{"bar":1}}"#
            );

            fs::remove_dir_all(test_root).unwrap();
        }

        #[test]
        fn migrate_legacy_tasks_json_reports_invalid_target_dir() {
            let test_root = temp_dir().join("migrate_legacy_tasks_json_reports_invalid_target_dir");
            let hot_update_root = test_root.join("hot_update");
            let resource_dir = hot_update_root.join("resource");
            let old_tasks_json = resource_dir.join("tasks.json");
            let new_tasks_dir = resource_dir.join("tasks");

            resource_dir.ensure().unwrap();
            fs::write(&old_tasks_json, r#"{"foo":"bar"}"#).unwrap();
            fs::write(&new_tasks_dir, "not a directory").unwrap();

            let err = super::migrate_legacy_tasks_json(&resource_dir, &hot_update_root)
                .expect_err("migration should fail when target parent is a file");

            assert_eq!(
                err.to_string(),
                format!("Expected {} to be a directory", new_tasks_dir.display())
            );

            fs::remove_dir_all(test_root).unwrap();
        }

        #[test]
        fn migrate_legacy_tasks_json_ignores_non_hot_update_resource() {
            let test_root = temp_dir().join("migrate_legacy_tasks_json_ignores_non_hot_update");
            let hot_update_root = test_root.join("hot_update");
            let resource_dir = test_root.join("resource");
            let old_tasks_json = resource_dir.join("tasks.json");
            let new_tasks_json = resource_dir.join("tasks").join("tasks.json");

            resource_dir.ensure().unwrap();
            fs::write(&old_tasks_json, r#"{"foo":"bar"}"#).unwrap();

            super::migrate_legacy_tasks_json(&resource_dir, &hot_update_root).unwrap();

            assert!(!new_tasks_json.exists());

            fs::remove_dir_all(test_root).unwrap();
        }
    }

    #[test]
    fn gpu_ocr_to_string() {
        assert_eq!(GpuOcr::Id(1).to_string(), "1");
        assert_eq!(
            GpuOcr::Selector("webgpu:0".to_owned()).to_string(),
            "webgpu:0"
        );
    }

    #[test]
    fn instance_options() {
        assert_matches!(
            InstanceOptions {
                touch_mode: None,
                ..Default::default()
            }
            .force_playtools(),
            InstanceOptions {
                touch_mode: Some(TouchMode::MacPlayTools),
                ..
            }
        );

        assert_matches!(
            InstanceOptions {
                touch_mode: Some(TouchMode::Adb),
                ..Default::default()
            }
            .force_playtools(),
            InstanceOptions {
                touch_mode: Some(TouchMode::MacPlayTools),
                ..
            }
        );
    }

    mod behavior_config {
        use serde_test::{Token, assert_de_tokens};

        use super::*;

        #[test]
        fn default() {
            assert_eq!(BehaviorConfig::default(), BehaviorConfig {
                auto_reconnect: true,
            });
        }

        #[test]
        fn deserialize() {
            // Empty map uses default (auto_reconnect = true)
            assert_de_tokens(&BehaviorConfig::default(), &[
                Token::Map { len: Some(0) },
                Token::MapEnd,
            ]);

            // Explicit false
            assert_de_tokens(
                &BehaviorConfig {
                    auto_reconnect: false,
                },
                &[
                    Token::Map { len: Some(1) },
                    Token::Str("auto_reconnect"),
                    Token::Bool(false),
                    Token::MapEnd,
                ],
            );
        }
    }
}
