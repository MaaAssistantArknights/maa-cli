//! Config v1 and its execution, which 0.9 removes.
//!
//! It only gets fixes for severe problems. New code must not depend on it.

pub mod asst;
mod callback;
mod external;
pub mod task;

use std::{path::Path, sync::atomic};

use anyhow::{Context, Result, bail};
use asst::{AsstConfig, Preset, ResolvedProfile};
use callback::summary;
use log::{debug, warn};
use maa_core::Assistant;
use maa_dirs::{Ensure, MAA_CORE_LIB};
use maa_executor::{DeviceLock, Env, device_dir};
use maa_types::InstanceOptionKey;
use task::TaskConfigTemplate;

use crate::{
    config::FindFile,
    context::AppContext,
    installer::{self, core_files::CoreFiles},
    run::{CommonArgs, Files, interrupt_flag},
};

fn find_profile(root: impl AsRef<Path>, profile: Option<&str>) -> Result<AsstConfig> {
    let root = root.as_ref();
    if let Some(profile) = profile {
        AsstConfig::find_file(join!(root, "profiles", profile))
            .context("Failed to find profile file!")
    } else if let Some(config) = AsstConfig::find_file_or_none(join!(root, "profiles", "default"))?
    {
        Ok(config)
    } else if let Some(config) = AsstConfig::find_file_or_none(join!(root, "asst"))? {
        warn!(
            "The config file `asst.toml` is deprecated, please use `profiles/default.toml` instead!"
        );
        Ok(config)
    } else {
        Ok(AsstConfig::default())
    }
}

/// The context of a single run.
///
/// It is created after the resources have been updated, because the profile refers to them.
struct RunContext<'a> {
    app: &'a AppContext,
    profile: ResolvedProfile,
    // The profile refers to these files.
    files: Files,
}

impl<'a> RunContext<'a> {
    fn new(app: &'a AppContext, config: AsstConfig) -> Result<Self> {
        let files = Files::find(app, config.resource.user_resource)?;
        Ok(Self {
            app,
            profile: config.resolve(files.resources.clone()),
            files,
        })
    }
}

/// Runs a task file of config v1.
fn run_core(app: &AppContext, file: &Path, args: CommonArgs) -> Result<()> {
    // Load asst config
    let mut asst_config = find_profile(app.dirs().config(), args.profile.as_deref())?;

    if let Some(addr) = &args.addr {
        asst_config.connection.set_address(addr);
    }
    if args.user_resource {
        asst_config.resource.use_user_resource();
    }

    // Auto update hot update resource
    crate::worker::block_on(async {
        installer::hot_update::update(app, true).await?;
        installer::resource::update(app, true).await
    })??;

    let mut cx = RunContext::new(app, asst_config)?;

    let task_config = TaskConfigTemplate::find_file(file)
        .context("Failed to find task file!")?
        .init()
        .context("Failed to initialize task config!")?;
    if let Some(resource) = task_config.client_type.to_resource() {
        cx.profile.resources.use_global_resource(resource);
    }

    // Load and setup MaaCore
    load_core(&cx.files.core).context("Failed to load MaaCore!")?;
    setup_core(&cx)?;
    let profile = &cx.profile;

    let stop_bool = interrupt_flag()?;

    // Create and setup Assistant
    let auto_reconnect = profile.behavior.auto_reconnect && !args.no_auto_reconnect;
    let http = reqwest::blocking::Client::builder()
        .user_agent(format!("maa-cli/{}", crate::state::CLI_VERSION_STR))
        .connect_timeout(std::time::Duration::from_secs(30));
    #[cfg(target_os = "android")]
    let http = http.tls_backend_preconfigured(crate::state::android_tls()?);
    let (maa_callback, offline_stop) = callback::MaaCallback::new(http.build()?, auto_reconnect);
    let asst = Assistant::new_with_callback(maa_callback)
        .context("Failed to create Assistant: resources may not be loaded")?;
    profile.instance_options.apply_to(&asst)?;
    debug!("Setting client type to {}", task_config.client_type);
    asst.set_instance_option(
        InstanceOptionKey::ClientType,
        task_config.client_type.to_str(),
    )
    .context("Failed to set client type")?;

    // Register tasks to Assistant and prepare summary
    let mut task_summary = (!args.no_summary).then(summary::Summary::new);
    for task in task_config.tasks {
        let task_type = task.task_type;
        let params = serde_json::to_string_pretty(&task.params)?;
        debug!(
            "Adding task [{}] with params: {params}",
            task.name_or_default(),
        );
        let id = asst
            .append_task(task_type, params.as_str())
            .with_context(|| {
                format!(
                    "Failed to add task {} with params: {params}",
                    task.name_or_default(),
                )
            })?;

        if let Some(s) = task_summary.as_mut() {
            s.insert(id, task.name, task_type);
        }
    }
    if let Some(s) = task_summary {
        summary::init(s);
    }

    if !args.dry_run {
        // Prepare connection
        let (adb_path, address, config) = profile.connection.connect_args();
        let preset = profile.connection.preset();
        let _lock = lock_device(app.dirs().state(), preset, &address)?;

        // Launch external apps
        let app: Option<Box<dyn external::ExternalApp>> = match preset {
            #[cfg(target_os = "macos")]
            Preset::PlayCover => Some(Box::new(external::PlayCoverApp::new(
                task_config.client_type,
                address.as_ref(),
            ))),
            #[cfg(target_os = "linux")]
            Preset::Waydroid => Some(Box::new(external::WaydroidApp::new(&adb_path))),
            _ => None,
        };

        // Startup external app or query its runtime address if available
        let runtime_address = app
            .as_deref()
            .map(|app| app.open(task_config.start_app))
            .transpose()?
            .flatten();

        let address = runtime_address.as_deref().unwrap_or(&address);

        // Connect to game or emulator
        asst.async_connect(adb_path.as_ref(), address, config, true)?;

        debug!("Starting MAA...");
        asst.start()?;

        while asst.running() {
            if stop_bool.load(atomic::Ordering::Relaxed) {
                bail!("Interrupted by user!");
            }
            if offline_stop.load(atomic::Ordering::Relaxed) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }

        debug!("Stopping MAA...");
        asst.stop()?;

        // Close external app
        if let (Some(app), true) = (app.as_deref(), task_config.close_app) {
            debug!("Closing external app...");
            app.close().context("Failed to close external app")?;
        }
    }

    // TODO: Better ways to restore signal handlers?
    stop_bool.store(true, atomic::Ordering::Relaxed);

    Ok(())
}

// Wrapper for run_core, always try to display summary even if error occurred
// It's safe to display summary even if summary is not initialized
pub fn run(app: &AppContext, file: &Path, args: CommonArgs) -> Result<()> {
    if app.batch() {
        maa_task_params_v1::userinput::enable_batch_mode();
    }

    let ret = run_core(app, file, args);

    summary::display();

    ret?;

    if callback::MAA_CORE_ERRORED.load(atomic::Ordering::Relaxed) {
        bail!("Some error occurred during running task!");
    }

    Ok(())
}

/// Locks the device in the same way as config v2.
fn lock_device(state_dir: &Path, preset: Preset, address: &str) -> Result<DeviceLock> {
    let env = matches!(preset, Preset::Waydroid).then_some(&Env::Waydroid);
    Ok(DeviceLock::new(&device_dir(state_dir, env, address))?)
}

fn load_core(core: &CoreFiles) -> Result<()> {
    if Assistant::loaded() {
        debug!("MaaCore already loaded");
        return Ok(());
    }

    if let Some(lib_dir) = core.library() {
        debug!("Loading MaaCore from: {}", lib_dir.display());
        Assistant::load(lib_dir.join(MAA_CORE_LIB))
    } else {
        debug!("MaaCore not found, trying to load from system library path");
        Assistant::load(MAA_CORE_LIB)
    }
    .context("Failed to load MaaCore!")?;

    Ok(())
}

fn setup_core(cx: &RunContext) -> Result<()> {
    let dirs = cx.app.dirs();
    debug!("Setting user directory: {}", dirs.state().display());
    Assistant::set_user_dir(dirs.state().ensure()?).context("Failed to set user directory!")?;

    cx.profile.static_options.apply()?;
    cx.profile.resources.load(dirs.hot_update_resource())?;

    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::env::{self, temp_dir};

    use maa_dirs::Dirs;

    use super::*;

    #[test]
    #[ignore = "need installed MaaCore"]
    fn basic_ffi() {
        if env::var_os("SKIP_CORE_TEST").is_some() {
            return;
        }
        assert!(!Assistant::loaded());
        let core = CoreFiles::find(&Dirs::default()).unwrap();
        load_core(&core).unwrap();
        assert!(Assistant::loaded());
        load_core(&core).unwrap();
        assert!(Assistant::loaded());
        Assistant::unload().unwrap();
        assert!(!Assistant::loaded());
    }

    #[test]
    fn device_is_locked_for_config_v2() {
        let state = tempfile::tempdir().unwrap();
        for (preset, address, env, address_of_v2) in [
            (Preset::Adb, "emulator-5554", None, "127.0.0.1:5555"),
            (Preset::Waydroid, "waydroid", Some(&Env::Waydroid), ""),
        ] {
            let dir = device_dir(state.path(), env, address_of_v2);
            let lock = lock_device(state.path(), preset, address).unwrap();
            assert!(matches!(
                DeviceLock::new(&dir),
                Err(maa_executor::Error::InUse)
            ));
            drop(lock);
            assert!(DeviceLock::new(&dir).is_ok());
        }
    }

    #[test]
    fn test_find_profile() {
        let test_dir = temp_dir().join("maa_test_find_profile");
        test_dir.ensure_clean().unwrap();

        let sample_str = r#"
            [connection]
            address = "test_addr"
        "#;

        let sample_config = {
            let mut config = AsstConfig::default();
            config.connection.set_address("test_addr");
            config
        };

        assert_eq!(
            find_profile(&test_dir, None).unwrap(),
            AsstConfig::default()
        );

        let backcompat_path = test_dir.join("asst.toml");
        let default_path = test_dir.join("profiles").join("default.toml");
        let test_path = test_dir.join("profiles").join("test.toml");

        std::fs::write(&backcompat_path, sample_str).unwrap();
        assert_eq!(find_profile(&test_dir, None).unwrap(), sample_config);
        std::fs::remove_file(&backcompat_path).unwrap();

        std::fs::create_dir(test_dir.join("profiles")).unwrap();

        std::fs::write(&default_path, sample_str).unwrap();
        assert_eq!(find_profile(&test_dir, None).unwrap(), sample_config);
        std::fs::remove_file(&default_path).unwrap();

        std::fs::write(&test_path, sample_str).unwrap();
        assert_eq!(
            find_profile(&test_dir, None).unwrap(),
            AsstConfig::default()
        );
        assert_eq!(
            find_profile(&test_dir, Some("test")).unwrap(),
            sample_config
        );
        std::fs::remove_file(&test_path).unwrap();

        std::fs::remove_dir_all(&test_dir).unwrap();
    }
}
