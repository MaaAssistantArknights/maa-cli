mod files;
pub(crate) use files::Files;

pub mod preset;

mod v2;
use std::{
    num::NonZeroU32,
    path::{Path, PathBuf},
    str::FromStr,
    sync::{Arc, atomic::AtomicBool},
};

use anyhow::{Context, Result, bail};
use clap::Args;
use log::warn;
use maa_config::task::{TimeZone, current_remainder};
use maa_types::ClientType;
use signal_hook::consts::TERM_SIGNALS;
pub(crate) use v2::{ActiveRun, Summary, click, screencap};

use crate::{
    config::{find_config_file, is_v2, read_version},
    context::AppContext,
    legacy, worker,
};

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Args, Default)]
pub struct CommonArgs {
    /// Profile name, default to `default`
    ///
    /// A profile is a file in the directory `$MAA_CONFIG_DIR/profiles/`,
    /// which describes the device and the game client.
    /// Its name is the name of the file without the extension.
    #[arg(short, long, verbatim_doc_comment)]
    pub profile: Option<String>,
    /// Load resources from the config directory
    ///
    /// By default, MaaCore loads resources from the resource installed with MaaCore.
    /// If you want to modify some configuration of MaaCore or you want to use your own resources,
    /// you can use this option to load resources from the `resource` directory,
    /// which is a subdirectory of the config directory.
    ///
    /// This option can also be enabled by `user_resource` in the profile.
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
    /// Preview the tasks without connecting to the game
    ///
    /// Config v2 prints the plan. With config v1, add -vv to see task parameters in the log.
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
    /// Exit immediately and let the daemon execute the tasks in the background
    ///
    /// This requires a running daemon. The exit status only tells whether the tasks were
    /// submitted. Use `maa watch` to see their progress and results.
    #[arg(short, long, conflicts_with = "dry_run")]
    pub detach: bool,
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
    worker::block_on(v2::Runner::new(app, &args)?.run_preset(preset))?
}

/// Starts the game and logs in, which requires a profile of config v2.
pub fn start_game(app: &AppContext, args: CommonArgs) -> Result<()> {
    worker::block_on(v2::Runner::new(app, &args)?.start_game())?
}

/// Closes the game, which requires a profile of config v2.
pub fn close_game(app: &AppContext, args: CommonArgs) -> Result<()> {
    worker::block_on(v2::Runner::new(app, &args)?.close_game())?
}

/// Starts the environment that the game runs in, which requires a profile of config v2.
pub fn start_device(app: &AppContext, profile: Option<String>) -> Result<()> {
    worker::block_on(
        v2::Runner::new(app, &CommonArgs {
            profile,
            ..CommonArgs::default()
        })?
        .start_device(),
    )?
}

/// Stops the environment that the game runs in, which requires a profile of config v2.
pub fn stop_device(app: &AppContext, profile: Option<String>) -> Result<()> {
    worker::block_on(
        v2::Runner::new(app, &CommonArgs {
            profile,
            ..CommonArgs::default()
        })?
        .stop_device(),
    )?
}

/// The `--timezone` of `maa remainder`, with the client for game time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemainderTimeZone(pub TimeZone, pub ClientType);

impl FromStr for RemainderTimeZone {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text {
            "Local" => return Ok(Self(TimeZone::Local, ClientType::default())),
            "Game" => {
                return Err(
                    "use the name of a client such as `Official` instead of `Game`".to_owned(),
                );
            }
            _ => {}
        }
        if let Ok(hours) = text.parse::<i64>()
            && let Some(timezone) = TimeZone::from_hours(hours)
        {
            return Ok(Self(timezone, ClientType::default()));
        }
        if !text.is_empty()
            && let Ok(client_type) = text.parse::<ClientType>()
        {
            return Ok(Self(TimeZone::Game, client_type));
        }
        Err("`timezone` must be `Local`, a UTC offset from -12 to 14, or a client name such as `Official`".to_owned())
    }
}

/// Returns the remainder of the current day in a cycle of `divisor` days, in local time by default.
pub fn remainder(divisor: NonZeroU32, timezone: Option<RemainderTimeZone>) -> u32 {
    let RemainderTimeZone(timezone, client_type) = timezone.unwrap_or(RemainderTimeZone(
        TimeZone::default(),
        ClientType::default(),
    ));
    current_remainder(divisor, timezone, client_type)
}

pub(crate) fn task_file(app: &AppContext, path: &Path) -> PathBuf {
    let path = app
        .dirs()
        .abs_config(path, Some("tasks"))
        .unwrap_or_else(|| path.to_owned());
    find_config_file(&path).unwrap_or(path)
}

fn migration_guide() -> String {
    let version = &*crate::state::CLI_VERSION;
    let tag = if version.pre.starts_with("nightly.") {
        "nightly".to_owned()
    } else {
        format!("v{version}")
    };
    format!(
        "https://github.com/MaaAssistantArknights/maa-cli/blob/{tag}/docs/en-US/09-migration.md#migrate-v1-files"
    )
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
    let file = task_file(app, path.as_ref());
    let runner = v2::Runner::find(app, &args)?;
    // Each version reports a missing file on its own.
    let version = file.exists().then(|| read_version(&file)).transpose()?;
    if version.as_ref().map_or(runner.is_some(), is_v2) {
        let runner = runner.map_or_else(|| v2::Runner::new(app, &args), Ok)?;
        return worker::block_on(runner.run_file(&file, answers))?;
    }
    if runner.is_some() {
        bail!(
            "The profile uses config v2, but the task file {} does not. See {}",
            file.display(),
            migration_guide()
        );
    }
    if !answers.is_empty() {
        bail!("`--set` requires config v2");
    }
    if args.detach {
        bail!("`--detach` requires config v2");
    }
    if version == Some(None) {
        warn!(
            "{} uses config v1, which 0.9 will not support. See {} or set \
             `version` to 1 to hide this warning",
            file.display(),
            migration_guide()
        );
    }
    legacy::run(app, &file, args)
}
