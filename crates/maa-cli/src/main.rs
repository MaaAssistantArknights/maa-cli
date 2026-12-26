#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

use clap_complete::CompleteEnv;
use maa_dirs as dirs;
#[macro_use(join)]
extern crate maa_dirs;

mod log;
mod state;

mod activity;
mod cleanup;
mod command;
mod config;
mod context;
mod daemon;
mod installer;
mod legacy;
mod run;
mod service;
mod tasks;
mod worker;

use std::time::Duration;

use ::log::Level;
use anyhow::{Context, Result};
use clap::{CommandFactory, Parser};

use crate::{
    command::{Cli, Command, Component, Dir},
    context::AppContext,
    installer::core_files::CoreFiles,
};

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

    let level = match cli.command {
        // It has no other purpose than to show the progress.
        Command::Watch { .. } => Level::Info,
        _ => Level::Warn,
    };
    cli.log.init_logger(level)?;

    let cx = &AppContext::new(dirs::Dirs::default(), cli.batch);

    match cli.command {
        #[cfg(feature = "core_installer")]
        Command::Install { force, common } => {
            installer::maa_core::install(cx, force, &common)?;
            installer::hot_update::update(cx, false)?;
            installer::resource::update(cx, false)?;
            installer::print_cleanup_hint(cx.dirs());
        }
        #[cfg(feature = "core_installer")]
        Command::Update { common } => {
            installer::maa_core::update(cx, &common)?;
            installer::hot_update::update(cx, false)?;
            installer::resource::update(cx, false)?;
            installer::print_cleanup_hint(cx.dirs());
        }
        #[cfg(feature = "cli_installer")]
        Command::SelfC(self_c) => match self_c {
            command::SelfCommand::Update { common, force } => {
                installer::maa_cli::update(cx, &common, force)?
            }
        },
        Command::HotUpdate => {
            installer::hot_update::update(cx, false)?;
            installer::resource::update(cx, false)?;
            installer::print_cleanup_hint(cx.dirs());
        }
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
            Dir::HotUpdate => println!("{}", installer::resource::root(cx)?.display()),
            Dir::Config => println!("{}", dirs::config().display()),
            Dir::Cache => println!("{}", dirs::cache().display()),
            Dir::Log => println!("{}", dirs::log().display()),
        },
        Command::Version { component } => {
            match component {
                Component::All | Component::MaaCLI => {
                    println!("maa-cli v{}", state::CLI_VERSION_STR)
                }
                _ => {}
            }
            match component {
                Component::All | Component::MaaCore => {
                    println!("MaaCore {}", CoreFiles::find(cx.dirs())?.version()?)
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
        Command::Serve {
            idle_timeout,
            no_console,
        } => {
            if no_console {
                service::close_console();
            }
            daemon::serve(cx, Duration::from_secs(idle_timeout))?
        }
        Command::Service(command) => service::run(cx, command)?,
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
        Command::Migrate(command::MigrateCommand::V1(command)) => match command {
            command::MigrateV1Command::Profile { input, output } => {
                config::migrate::v1::profile(&input, &output)?
            }
            command::MigrateV1Command::Task { input, output } => {
                config::migrate::v1::task(&input, &output)?
            }
        },
        Command::Activity { client } => activity::display_stage_activity(cx, client)?,
        Command::Remainder {
            divisor,
            timezone,
            profile,
        } => println!("{}", run::remainder(cx, divisor, timezone, profile)?),
        Command::Cleanup { targets } => cleanup::cleanup(cx, &targets)?,
        Command::List => {
            print!("{}", tasks::Tasks::new()?)
        }
        Command::Import(opts) => config::import::import(cx, opts)?,
        Command::Complete { shell } => {
            clap_complete::generate(shell, &mut Cli::command(), "maa", &mut std::io::stdout());
        }
        Command::Init {
            name,
            format,
            force,
        } => config::init::init(cx, name.as_deref(), format, force)?,
        Command::Mangen { path } => {
            clap_mangen::generate_to(Cli::command(), path)?;
        }
    }

    Ok(())
}
