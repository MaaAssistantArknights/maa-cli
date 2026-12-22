#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

use clap_complete::CompleteEnv;
use maa_dirs as dirs;
use maa_resource::UpdateMode;
#[macro_use(join)]
extern crate maa_dirs;

mod log;
mod state;

mod activity;
mod cleanup;
mod command;
mod config;
mod core_files;
mod installer;
mod resource;
mod run;
mod tasks;
mod v2;

use anyhow::{Context, Result};
use clap::{CommandFactory, Parser};
use maa_question::Resolver;
use once_cell::sync::OnceCell;

use crate::{
    command::{Cli, Command, Component, Dir},
    config::{FindFileOrDefault, asst::ResolvedProfile, cli::CLIConfig},
};

#[derive(Default)]
struct App {
    batch: bool,
    run_args: run::CommonArgs,
    dirs: OnceCell<dirs::Dirs>,
    config: OnceCell<CLIConfig>,
    http: OnceCell<ureq::Agent>,
    core_files: OnceCell<core_files::CoreFiles>,
    resource_snapshot: OnceCell<Option<maa_resource::Snapshot>>,
    profile: OnceCell<ResolvedProfile>,
}

fn main() -> Result<()> {
    if let Some(helper) = std::env::var_os("SSH_ASKPASS")
        && dunce::simplified(&std::env::current_exe()?)
            == dunce::simplified(std::path::Path::new(&helper))
    {
        return resource::askpass(&App::new(true));
    }

    CompleteEnv::with_factory(Cli::command)
        .var("MAA_COMPLETE")
        .complete();

    let cli = Cli::parse();

    cli.log.init_logger()?;

    App::new(cli.batch).run(cli.command)
}

impl App {
    fn new(batch: bool) -> Self {
        Self {
            batch,
            ..Self::default()
        }
    }

    fn dirs(&self) -> &dirs::Dirs {
        self.dirs.get_or_init(dirs::Dirs::default)
    }

    fn config(&self) -> Result<&CLIConfig> {
        self.config.get_or_try_init(|| {
            CLIConfig::find_file_or_default(self.dirs().config().join("cli"))
                .context("Failed to load CLI config")
        })
    }

    fn http(&self) -> Result<&ureq::Agent> {
        self.http
            .get_or_try_init(|| Ok(state::http_agent(self.config()?.github_proxy())))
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
            dirs: Self::test_dirs(root).into(),
            ..Self::new(true)
        }
    }

    #[cfg(test)]
    fn for_test() -> Self {
        Self {
            config: CLIConfig::default().into(),
            ..Self::new(true)
        }
    }

    fn resolver(&self) -> Resolver<'static> {
        if self.batch {
            Resolver::batch()
        } else {
            Resolver::stdio()
        }
    }

    fn run(self, command: Command) -> Result<()> {
        match command {
            #[cfg(feature = "core_installer")]
            Command::Install { force, common } => {
                self.install_core(force, &common)?;
                self.hot_update(UpdateMode::Automatic)?;
                self.update_resources(UpdateMode::Force)?;
            }
            #[cfg(feature = "core_installer")]
            Command::Update { common } => {
                self.update_core(&common)?;
                self.hot_update(UpdateMode::Automatic)?;
                self.update_resources(UpdateMode::Force)?;
            }
            #[cfg(feature = "cli_installer")]
            Command::SelfC(self_c) => match self_c {
                command::SelfCommand::Update { common, force } => {
                    self.update_cli(&common, force)?
                }
            },
            Command::HotUpdate => {
                self.hot_update(UpdateMode::Force)?;
                self.update_resources(UpdateMode::Force)?;
            }
            Command::Dir { dir } => match dir {
                Dir::Data => println!("{}", self.dirs().data().display()),
                Dir::Library => {
                    println!(
                        "{}",
                        self.core_files()?
                            .library
                            .as_ref()
                            .context("Library not found")?
                            .display()
                    )
                }
                Dir::Resource => {
                    println!(
                        "{}",
                        self.core_files()?
                            .resource
                            .as_ref()
                            .context("Resource not found")?
                            .display()
                    )
                }
                Dir::HotUpdate => println!("{}", self.resource_root()?.display()),
                Dir::Config => println!("{}", self.dirs().config().display()),
                Dir::Cache => println!("{}", self.dirs().cache().display()),
                Dir::Log => println!("{}", self.dirs().log().display()),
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
            Command::Run { task, set, common } => self.run_file(&task, common, &set)?,
            Command::StartUp { params, common } => self.run_preset(params, common)?,
            Command::CloseDown {
                runtime: true,
                common,
                ..
            } => self.stop_runtime(&common)?,
            Command::CloseDown { params, common, .. } => self.run_preset(params, common)?,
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
            }) => self.migrate_wpf(
                &input,
                output.as_deref(),
                profile_name,
                custom_schedule.as_deref(),
            )?,
            Command::Activity { client } => activity::display_stage_activity(&self, client)?,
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
                print!("{}", tasks::Tasks::new_with(self.dirs().config())?)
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
            Command::Worker => maa_worker::serve()?,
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
        let first = App::for_test_at(tmp.path());
        let path = tmp.path().join("config/cli.toml");
        fs::create_dir_all(tmp.path().join("config"))?;
        fs::write(&path, "github_proxy = 'https://proxy.example/'")?;
        let first_http = first.http()?;
        fs::write(&path, "")?;
        let second = App {
            batch: false,
            ..App::for_test_at(tmp.path())
        };

        assert_eq!(
            first.config()?.github_proxy().as_deref(),
            Some("https://proxy.example")
        );
        assert_eq!(second.config()?.github_proxy(), None);
        assert!(std::ptr::eq(first_http, first.http()?));
        assert!(first.batch);
        assert!(!second.batch);
        Ok(())
    }

    #[test]
    fn app_initializes_only_requested_dependencies() -> Result<()> {
        let app = App::new(false);
        assert!(app.dirs.get().is_none());
        assert!(app.config.get().is_none());
        assert!(app.http.get().is_none());
        assert!(app.profile.get().is_none());
        app.dirs();
        assert!(app.config.get().is_none());

        let tmp = tempfile::tempdir()?;
        let app = App::for_test_at(tmp.path());
        app.config()?;
        assert!(app.http.get().is_none());
        app.http()?;
        assert!(app.profile.get().is_none());
        Ok(())
    }
}
