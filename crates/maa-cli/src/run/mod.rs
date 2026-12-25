mod callback;
use callback::summary;

mod external;

pub mod preset;

mod v2;

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{self, AtomicBool},
    },
};

use anyhow::{Context, Result, bail};
use clap::Args;
use log::{debug, warn};
use maa_core::Assistant;
use maa_dirs::{Dirs, Ensure, MAA_CORE_LIB};
use maa_types::InstanceOptionKey;
use signal_hook::consts::TERM_SIGNALS;
pub use v2::WORKER;

use crate::{
    config::{
        FindFile,
        asst::{AsstConfig, ResolvedProfile},
        find_config_file, is_v2, read_version,
        task::TaskConfigTemplate,
    },
    context::AppContext,
    installer::{self, core_files::CoreFiles, resource::MaaResource},
};

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Args, Default)]
pub struct CommonArgs {
    /// ADB serial number of device or MaaTools address set in PlayCover
    ///
    /// By default, MaaCore connects to game with ADB,
    /// and this parameter is the serial number of the device
    /// (default to `emulator-5554` if not specified here and not set in config file).
    /// And if you want to use PlayCover,
    /// you need to set the connection type to PlayCover in the config file
    /// and then you can specify the address of MaaTools here.
    #[arg(short, long, verbatim_doc_comment)]
    pub addr: Option<String>,
    /// Profile (asst config file) name
    ///
    /// A profile is a config file that contains the configuration passed to MaaCore.
    /// By default, we will try to load the config file `$MAA_CONFIG_DIR/profiles/default.toml`.
    /// If the file does not exist, we will try to load the config file `$MAA_CONFIG_DIR/asst.toml`
    /// for backward compatibility, which is the old config file name.
    /// If you want to use another config file, you can specify the profile name here.
    /// The config file should be placed in the directory `$MAA_CONFIG_DIR/profiles/`.
    #[arg(short, long, verbatim_doc_comment)]
    pub profile: Option<String>,
    /// Load resources from the config directory
    ///
    /// By default, MaaCore loads resources from the resource installed with MaaCore.
    /// If you want to modify some configuration of MaaCore or you want to use your own resources,
    /// you can use this option to load resources from the `resource` directory,
    /// which is a subdirectory of the config directory.
    ///
    /// This option can also be enabled by setting the value of the key `user_resource` to true
    /// in the asst configure file `$MAA_CONFIG_DIR/asst.toml`.
    ///
    /// Note:
    /// CLI will load resources shipped with MaaCore firstly,
    /// then some client specific or platform specific when needed,
    /// lastly, it will load resources from the config directory.
    /// MaaCore will overwrite the resources loaded before,
    /// if there are some resources with the same name.
    /// Use at your own risk!
    #[arg(long, verbatim_doc_comment)]
    pub user_resource: bool,
    /// Parse the your config but do not connect to the game
    ///
    /// This option is useful when you want to check your config file.
    /// It will parse your config file and set the log level to debug.
    /// If there are some errors in your config file,
    /// it will print the error message and exit.
    #[arg(long, verbatim_doc_comment)]
    pub dry_run: bool,
    /// Do not display task summary
    ///
    /// By default, maa will display task summary after all tasks are finished.
    /// If you want to disable this behavior, you can use this option.
    #[arg(long, verbatim_doc_comment)]
    pub no_summary: bool,
    /// Do not reconnect when game loses connection to server
    ///
    /// By default, maa will automatically reconnect when the game client
    /// loses connection to the game server. Use this option to
    /// disable this behavior for this run.
    #[arg(long, verbatim_doc_comment)]
    pub no_auto_reconnect: bool,
}

impl CommonArgs {
    pub fn apply_to(&self, config: &mut AsstConfig) {
        if let Some(addr) = self.addr.as_ref() {
            config.connection.set_address(addr);
        }

        if self.user_resource {
            config.resource.use_user_resource();
        }
    }
}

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
    // These keep the files that the profile refers to on disk.
    core: CoreFiles,
    _maa_resource: Option<MaaResource>,
}

impl<'a> RunContext<'a> {
    fn new(app: &'a AppContext, config: AsstConfig) -> Result<Self> {
        let core = CoreFiles::find(app.dirs())?;
        let maa_resource = installer::resource::installed(app)?;
        Ok(Self {
            app,
            profile: config.resolve(app.dirs(), core.resource(), maa_resource.as_ref()),
            core,
            _maa_resource: maa_resource,
        })
    }
}

/// Returns a flag that is set by Ctrl-C and termination signals.
///
/// While it is set, another one of these signals ends the process.
fn interrupt_flag() -> Result<Arc<AtomicBool>> {
    let flag = Arc::new(AtomicBool::new(false));
    for signal in TERM_SIGNALS {
        signal_hook::flag::register_conditional_default(*signal, Arc::clone(&flag))
            .context("Failed to register signal handler!")?;
        signal_hook::flag::register(*signal, Arc::clone(&flag))
            .context("Failed to register signal handler!")?;
    }
    Ok(flag)
}

/// Runs a task file of config v1.
fn run_core(app: &AppContext, file: &Path, args: CommonArgs) -> Result<()> {
    // Load asst config
    let mut asst_config = find_profile(app.dirs().config(), args.profile.as_deref())?;

    args.apply_to(&mut asst_config);

    // Auto update hot update resource
    installer::hot_update::update(app)?;
    installer::resource::update(app, true)?;

    let mut cx = RunContext::new(app, asst_config)?;

    let task_config = TaskConfigTemplate::find_file(file)
        .context("Failed to find task file!")?
        .init()
        .context("Failed to initialize task config!")?;
    if let Some(resource) = task_config.client_type.resource() {
        cx.profile.resources.use_global_resource(resource);
    }

    // Load and setup MaaCore
    load_core(&cx.core).context("Failed to load MaaCore!")?;
    setup_core(&cx)?;
    let profile = &cx.profile;

    let stop_bool = interrupt_flag()?;

    // Create and setup Assistant
    let auto_reconnect = profile.behavior.auto_reconnect && !args.no_auto_reconnect;
    let (maa_callback, offline_stop) =
        callback::MaaCallback::new(app.http()?.clone(), auto_reconnect);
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

        // Launch external apps
        let app: Option<Box<dyn external::ExternalApp>> = match profile.connection.preset() {
            #[cfg(target_os = "macos")]
            crate::config::asst::Preset::PlayCover => Some(Box::new(external::PlayCoverApp::new(
                task_config.client_type,
                address.as_ref(),
            ))),
            #[cfg(target_os = "linux")]
            crate::config::asst::Preset::Waydroid => {
                Some(Box::new(external::WaydroidApp::new(&adb_path)))
            }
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
fn run(app: &AppContext, file: &Path, args: CommonArgs) -> Result<()> {
    let ret = run_core(app, file, args);

    summary::display();

    ret?;

    if callback::MAA_CORE_ERRORED.load(atomic::Ordering::Relaxed) {
        bail!("Some error occurred during running task!");
    }

    Ok(())
}

/// Runs a single task, which requires a profile of config v2.
pub fn run_preset(app: &AppContext, preset: impl preset::Preset, args: CommonArgs) -> Result<()> {
    v2::Runner::new(app, &args)?.run_preset(preset)
}

/// Stops the environment that the game runs in, which requires a profile of config v2.
pub fn stop_env(app: &AppContext, args: CommonArgs) -> Result<()> {
    v2::Runner::new(app, &args)?.stop_env()
}

/// Runs a task file, which must have the same version as the profile.
///
/// `answers` are the answers to questions by their ID, which require config v2.
pub fn run_custom(
    app: &AppContext,
    path: impl AsRef<Path>,
    answers: &[(String, String)],
    args: CommonArgs,
) -> Result<()> {
    let path = path.as_ref();
    let path = app
        .dirs()
        .abs_config(path, Some("tasks"))
        .unwrap_or_else(|| path.to_owned());

    let file = find_config_file(&path).unwrap_or(path);
    let runner = v2::Runner::find(app, &args)?;
    // Each version reports a missing file on its own.
    let version = file.exists().then(|| read_version(&file)).transpose()?;
    if version.as_ref().map_or(runner.is_some(), is_v2) {
        let runner = runner.map_or_else(|| v2::Runner::new(app, &args), Ok)?;
        return runner.run_file(&file, answers);
    }
    if runner.is_some() {
        bail!(
            "The profile uses config v2, but the task file {} does not. Convert it with `maa \
             migrate v1 task`",
            file.display()
        );
    }
    if !answers.is_empty() {
        bail!("`--set` requires config v2");
    }
    if version == Some(None) {
        warn!(
            "{} uses config v1, which 0.9 will not support. Convert it with `maa migrate v1 task` \
             and the profile with `maa migrate v1 profile`, or set `version` to 1 to hide this",
            file.display()
        );
    }
    run(app, &file, args)
}

pub fn core_version() -> Result<String> {
    load_core(&CoreFiles::find(&Dirs::default())?)?;

    let v_str = Assistant::get_version().context("Failed to get MaaCore version!")?;

    Assistant::unload()?;

    Ok(v_str)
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

    use super::*;

    #[test]
    #[ignore = "need installed MaaCore"]
    fn basic_ffi() {
        if env::var_os("SKIP_CORE_TEST").is_some() {
            return;
        }
        core_version().unwrap();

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
