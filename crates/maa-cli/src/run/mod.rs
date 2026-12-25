mod files;
pub(crate) use files::{Files, migrate_legacy_tasks_json};

pub mod preset;

mod v2;

use std::{
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};

use anyhow::{Context, Result, bail};
use clap::Args;
use log::warn;
use signal_hook::consts::TERM_SIGNALS;
pub use v2::WORKER;

use crate::{
    config::{find_config_file, is_v2, read_version},
    context::AppContext,
    legacy,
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

/// Returns a flag that is set by Ctrl-C and termination signals.
///
/// While it is set, another one of these signals ends the process.
pub(crate) fn interrupt_flag() -> Result<Arc<AtomicBool>> {
    let flag = Arc::new(AtomicBool::new(false));
    for signal in TERM_SIGNALS {
        signal_hook::flag::register_conditional_default(*signal, Arc::clone(&flag))
            .context("Failed to register signal handler!")?;
        signal_hook::flag::register(*signal, Arc::clone(&flag))
            .context("Failed to register signal handler!")?;
    }
    Ok(flag)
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
    legacy::run(app, &file, args)
}
