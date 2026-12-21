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
mod installer;
mod run;
mod tasks;

use anyhow::{Context, Result};
use clap::{CommandFactory, Parser};

use crate::{
    command::{Cli, Command, Component, Dir},
    config::{FindFileOrDefault, cli::CLIConfig},
};

struct App {
    dirs: dirs::Dirs,
    config: CLIConfig,
    http: ureq::Agent,
    batch: bool,
}

fn main() -> Result<()> {
    CompleteEnv::with_factory(Cli::command)
        .var("MAA_COMPLETE")
        .complete();

    let cli = Cli::parse();

    cli.log.init_logger()?;

    let app = App::new(dirs::Dirs::default(), cli.batch, &cli.command)?;
    app.run(cli.command)
}

impl App {
    fn new(dirs: dirs::Dirs, batch: bool, command: &Command) -> Result<Self> {
        let load = || CLIConfig::find_file_or_default(dirs.config().join("cli"));
        let config = match command {
            Command::Dir { .. }
            | Command::Version { .. }
            | Command::Init { .. }
            | Command::Cleanup { .. }
            | Command::Convert { .. }
            | Command::List
            | Command::Activity { .. }
            | Command::Remainder { .. }
            | Command::Migrate(_)
            | Command::Complete { .. }
            | Command::Mangen { .. } => CLIConfig::default(),
            // Import must also work when replacing a broken CLI config.
            Command::Import(_) => load().unwrap_or_default(),
            _ => load().context("Failed to load CLI config")?,
        };
        let http = state::http_agent(config.github_proxy());
        Ok(Self {
            dirs,
            config,
            http,
            batch,
        })
    }

    #[cfg(test)]
    fn test_dirs(root: &std::path::Path) -> dirs::Dirs {
        dirs::Dirs::from_roots(
            root.join("data"),
            root.join("config"),
            root.join("cache"),
            root.join("state"),
        )
    }

    #[cfg(test)]
    fn for_test_at(root: &std::path::Path) -> Self {
        Self {
            dirs: Self::test_dirs(root),
            ..Self::for_test()
        }
    }

    #[cfg(test)]
    fn for_test() -> Self {
        Self {
            dirs: dirs::Dirs::default(),
            config: CLIConfig::default(),
            http: state::http_agent(None),
            batch: true,
        }
    }

    fn run(&self, command: Command) -> Result<()> {
        if self.batch {
            maa_value::userinput::enable_batch_mode();
        }
        match command {
            #[cfg(feature = "core_installer")]
            Command::Install { force, common } => {
                self.install_core(force, &common)?;
                self.hot_update()?;
                self.update_resources(false)?;
            }
            #[cfg(feature = "core_installer")]
            Command::Update { common } => {
                self.update_core(&common)?;
                self.hot_update()?;
                self.update_resources(false)?;
            }
            #[cfg(feature = "cli_installer")]
            Command::SelfC(self_c) => match self_c {
                command::SelfCommand::Update { common, force } => {
                    self.update_cli(&common, force)?
                }
            },
            Command::HotUpdate => {
                self.hot_update()?;
                self.update_resources(false)?;
            }
            Command::Dir { dir } => match dir {
                Dir::Data => println!("{}", self.dirs.data().display()),
                Dir::Library => {
                    println!(
                        "{}",
                        self.dirs
                            .find_library(&std::env::current_exe()?)
                            .context("Library not found")?
                            .display()
                    )
                }
                Dir::Resource => {
                    println!(
                        "{}",
                        self.dirs
                            .find_resource(&std::env::current_exe()?)
                            .context("Resource not found")?
                            .display()
                    )
                }
                Dir::HotUpdate => println!("{}", self.dirs.maa_resource().display()),
                Dir::Config => println!("{}", self.dirs.config().display()),
                Dir::Cache => println!("{}", self.dirs.cache().display()),
                Dir::Log => println!("{}", self.dirs.log().display()),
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
            Command::Run { task, common } => self.run_custom(task, common)?,
            Command::StartUp { params, common } => self.run_preset(params, common)?,
            Command::CloseDown { params, common } => self.run_preset(params, common)?,
            Command::Fight { params, common } => self.run_preset(params, common)?,
            Command::Roguelike { params, common } => self.run_preset(params, common)?,
            Command::Copilot { params, common } => self.run_preset(params, common)?,
            Command::SSSCopilot { params, common } => self.run_preset(params, common)?,
            Command::ParadoxCopilot { params, common } => self.run_preset(params, common)?,
            Command::Reclamation { params, common } => self.run_preset(params, common)?,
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
                &input,
                output.as_deref(),
                profile_name,
                custom_schedule.as_deref(),
            )?,
            Command::Activity { client } => activity::display_stage_activity(client)?,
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
            Command::Cleanup { targets } => self.cleanup(&targets)?,
            Command::List => {
                print!("{}", tasks::Tasks::new_with(self.dirs.config())?)
            }
            Command::Import(opts) => self.import(opts)?,
            Command::Complete { shell } => {
                clap_complete::generate(shell, &mut Cli::command(), "maa", &mut std::io::stdout());
            }
            Command::Init {
                name,
                format,
                force,
            } => self.init(name.as_deref(), format, force)?,
            Command::Mangen { path } => {
                clap_mangen::generate_to(Cli::command(), path)?;
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn each_app_uses_its_own_config_snapshot() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dirs = || App::test_dirs(tmp.path());
        fs::create_dir_all(dirs().config())?;
        let path = dirs().config().join("cli.toml");
        fs::write(&path, "github_proxy = 'https://proxy.example/'")?;
        let first = App::new(dirs(), true, &Command::HotUpdate)?;
        fs::write(&path, "")?;
        let second = App::new(dirs(), false, &Command::HotUpdate)?;

        assert_eq!(
            first.config.github_proxy().as_deref(),
            Some("https://proxy.example")
        );
        assert_eq!(second.config.github_proxy(), None);
        assert!(first.batch);
        assert!(!second.batch);
        Ok(())
    }
}
