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
mod installer;
mod run;
mod tasks;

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
        .is_some_and(|arg| arg == run::WORKER)
    {
        log::Args::default().init_logger()?;
        return Ok(maa_worker::serve()?);
    }

    let cli = Cli::parse();

    cli.log.init_logger()?;

    let cx = &AppContext::new(dirs::Dirs::default(), cli.batch);

    match cli.command {
        #[cfg(feature = "core_installer")]
        Command::Install { force, common } => {
            installer::maa_core::install(cx, force, &common)?;
            installer::hot_update::update(cx)?;
            installer::resource::update(cx, false)?;
        }
        #[cfg(feature = "core_installer")]
        Command::Update { common } => {
            installer::maa_core::update(cx, &common)?;
            installer::hot_update::update(cx)?;
            installer::resource::update(cx, false)?;
        }
        #[cfg(feature = "cli_installer")]
        Command::SelfC(self_c) => match self_c {
            command::SelfCommand::Update { common, force } => {
                installer::maa_cli::update(cx, &common, force)?
            }
        },
        Command::HotUpdate => {
            installer::hot_update::update(cx)?;
            installer::resource::update(cx, false)?;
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
                Component::All | Component::MaaCore => println!(
                    "MaaCore {}",
                    state::CORE_VERSION_STR
                        .as_deref()
                        .context("Failed to get MaaCore version")?
                ),
                _ => {}
            }
        }
        Command::Run { task, set, common } => {
            if cli.batch {
                maa_task_params_v1::userinput::enable_batch_mode();
            }
            run::run_custom(cx, task, &set, common)?
        }
        Command::StartUp { common } => run::run_preset(cx, run::preset::StartUp, common)?,
        Command::CloseDown { runtime, common } => {
            if runtime {
                run::stop_env(cx, common)?
            } else {
                run::run_preset(cx, run::preset::CloseDown, common)?
            }
        }
        Command::Fight { params, common } => run::run_preset(cx, params, common)?,
        Command::Roguelike { params, common } => run::run_preset(cx, params, common)?,
        Command::Copilot { params, common } => run::run_preset(cx, params, common)?,
        Command::SSSCopilot { params, common } => run::run_preset(cx, params, common)?,
        Command::ParadoxCopilot { params, common } => run::run_preset(cx, params, common)?,
        Command::Reclamation { params, common } => run::run_preset(cx, params, common)?,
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
        Command::Remainder { divisor, timezone } => {
            use crate::config::task::{TimeOffset, remainder_of_day_mod};
            println!(
                "{}",
                remainder_of_day_mod(
                    timezone.map(TimeOffset::TimeZone).unwrap_or_default(),
                    divisor
                )
            );
        }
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
