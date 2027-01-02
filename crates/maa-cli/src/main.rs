#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

use clap_complete::CompleteEnv;
use maa_dirs as dirs;
#[macro_use(join)]
extern crate maa_dirs;

mod log;

mod activity;
mod cleanup;
mod command;
mod config;
mod context;
mod daemon;
mod installer;
mod legacy;
mod notice;
mod run;
mod service;
mod signal;
mod tasks;
mod worker;

use std::{sync::LazyLock, time::Duration};

use ::log::Level;
use anyhow::{Context, Result};
use clap::{CommandFactory, Parser};
use semver::Version;

#[cfg(feature = "core_installer")]
use crate::installer::maa_core;
use crate::{
    command::{Cli, Command, Component, Dir},
    context::AppContext,
    installer::core_files::CoreFiles,
};

const CLI_VERSION_STR: &str = env!("MAA_VERSION");

static CLI_VERSION: LazyLock<Version> =
    LazyLock::new(|| Version::parse(CLI_VERSION_STR).expect("CLI version string should be valid"));

fn main() -> Result<()> {
    CompleteEnv::with_factory(Cli::command)
        .var("MAA_COMPLETE")
        .complete();

    // As a subcommand, it would be listed in the completions.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == worker::WORKER)
    {
        log::Args::default().init_logger(Level::Warn)?;
        return Ok(maa_worker::serve()?);
    }

    let cli = Cli::parse();
    let cx = &AppContext::new(dirs::Dirs::default(), cli.batch);
    // Users of 0.7 need the link to the migration guide before the error about their configuration.
    let updated = notice::show(cx).unwrap_or(false);
    if needs_config(&cli.command) {
        check_config(cx.dirs())?;
    }
    cli.log.init_logger(Level::Info)?;
    if updated && !matches!(cli.command, Command::Daemon(_)) {
        daemon::check_version(cx);
    }

    match cli.command {
        #[cfg(feature = "core_installer")]
        Command::Install { force, common } => worker::block_on(async {
            maa_core::install(cx, force, &common).await?;
            installer::update_resources(cx, false).await
        })??,
        #[cfg(feature = "core_installer")]
        Command::Update { common } => worker::block_on(async {
            maa_core::update(cx, &common).await?;
            installer::update_resources(cx, false).await
        })??,
        #[cfg(feature = "cli_installer")]
        Command::SelfC(self_c) => match self_c {
            command::SelfCommand::Update { common, force } => {
                worker::block_on(installer::maa_cli::update(cx, &common, force))??
            }
        },
        Command::HotUpdate => worker::block_on(installer::update_resources(cx, false))??,
        Command::Dir { dir } => match dir {
            Dir::Data => println!("{}", dirs::data().display()),
            Dir::Library => {
                println!(
                    "{}",
                    CoreFiles::find(cx.dirs())?
                        .library()
                        .context("Library not found")?
                        .display()
                )
            }
            Dir::Resource => {
                println!(
                    "{}",
                    CoreFiles::find(cx.dirs())?
                        .resource()
                        .context("Resource not found")?
                        .display()
                )
            }
            Dir::HotUpdate => println!("{}", installer::resource::root(cx.dirs())?.display()),
            Dir::Config => println!("{}", dirs::config().display()),
            Dir::Cache => println!("{}", dirs::cache().display()),
            Dir::Log => println!("{}", dirs::log().display()),
        },
        Command::Version { component } => {
            match component {
                Component::All | Component::MaaCLI => {
                    println!("maa-cli v{CLI_VERSION_STR}")
                }
                _ => {}
            }
            match component {
                Component::All | Component::MaaCore => {
                    println!(
                        "MaaCore {}",
                        worker::block_on(CoreFiles::find(cx.dirs())?.version())??
                    )
                }
                _ => {}
            }
        }
        Command::Run { task, set, common } => run::run_custom(cx, task, &set, common)?,
        Command::StartUp { common } => run::start_game(cx, common)?,
        Command::CloseDown { common } => run::close_game(cx, common)?,
        Command::Device(command) => match command {
            command::DeviceCommand::Start { profile } => run::start_device(cx, profile)?,
            command::DeviceCommand::Stop { profile } => run::stop_device(cx, profile)?,
        },
        Command::Screencap { file, profile } => run::screencap(cx, profile, &file)?,
        Command::Click { x, y, profile } => run::click(cx, profile, x, y)?,
        Command::Fight { params, common } => run::run_preset(cx, params, common)?,
        Command::Roguelike { params, common } => run::run_preset(cx, params, common)?,
        Command::Copilot { params, common } => run::run_preset(cx, params, common)?,
        Command::SSSCopilot { params, common } => run::run_preset(cx, params, common)?,
        Command::ParadoxCopilot { params, common } => run::run_preset(cx, params, common)?,
        Command::Reclamation { params, common } => run::run_preset(cx, params, common)?,
        Command::Daemon(command) => match command {
            command::DaemonCommand::Serve { idle_timeout } => {
                daemon::serve(cx, Duration::from_secs(idle_timeout))?;
            }
            command::DaemonCommand::Service(command) => service::run(cx, command)?,
        },
        Command::Schedule(command) => service::schedule(cx, command)?,
        Command::Ps => daemon::ps(cx)?,
        Command::Watch { id } => daemon::watch(cx, id)?,
        Command::Cancel { ids } => daemon::cancel(cx, ids)?,
        Command::Convert {
            input,
            output,
            format,
        } => config::convert(&input, output.as_deref(), format)?,
        Command::Migrate(command::MigrateCommand::Wpf {
            input,
            output,
            profile_name,
            custom_schedule,
        }) => config::migrate::wpf(
            cx,
            &input,
            output.as_deref(),
            profile_name,
            custom_schedule.as_deref(),
        )?,
        Command::Activity { client } => activity::display_stage_activity(cx, client)?,
        Command::Remainder { divisor, timezone } => {
            println!("{}", run::remainder(divisor, timezone))
        }
        Command::Cleanup { targets } => cleanup::cleanup(cx, &targets)?,
        Command::List => {
            print!("{}", tasks::Tasks::new()?)
        }
        Command::Import(opts) => worker::block_on(config::import::import(cx, opts))??,
        Command::Complete { shell } => {
            clap_complete::generate(shell, &mut Cli::command(), "maa", &mut std::io::stdout());
        }
        Command::Init { device, name } => config::init::init(cx, device, &name)?,
        Command::Mangen { path } => {
            clap_mangen::generate_to(Cli::command(), path)?;
        }
    }

    Ok(())
}

fn needs_config(command: &Command) -> bool {
    use command::{DaemonCommand, ScheduleCommand, ServiceCommand};

    !matches!(
        command,
        Command::Dir { .. }
            | Command::Version { .. }
            | Command::Complete { .. }
            | Command::Mangen { .. }
            | Command::Activity { .. }
            | Command::Remainder { .. }
            | Command::Cleanup { .. }
            | Command::Convert { .. }
            | Command::Ps
            | Command::Watch { .. }
            | Command::Cancel { .. }
            | Command::Daemon(DaemonCommand::Service(
                ServiceCommand::Status | ServiceCommand::Stop | ServiceCommand::Uninstall
            ))
            | Command::Schedule(ScheduleCommand::List | ScheduleCommand::Remove { .. })
    )
}

fn check_config(dirs: &dirs::Dirs) -> Result<()> {
    use maa_str_ext::ToUtf8String;

    let Some(old) = &dirs.old_config else {
        return Ok(());
    };
    let new = dirs.config();
    if new.try_exists()? || !old.is_dir() {
        return Ok(());
    }
    let quote = |path: &std::path::Path| -> Result<String> {
        let path = path.to_utf8_string()?;
        Ok(if cfg!(windows) {
            path.replace('\'', "''")
        } else {
            path.replace('\'', "'\\''")
        })
    };
    let (old, new) = (quote(old)?, quote(new)?);
    if cfg!(windows) {
        anyhow::bail!(
            "The default configuration directory has changed. Copy your configuration in PowerShell:\n\
            [System.IO.Directory]::CreateDirectory('{new}')\n\
            Get-ChildItem -LiteralPath '{old}' -Force | Copy-Item -Destination '{new}' -Recurse -Force"
        );
    }
    anyhow::bail!(
        "The default configuration directory has changed. Copy your configuration:\n\
        mkdir -p '{new}'\ncp -R '{old}/.' '{new}'"
    );
}
