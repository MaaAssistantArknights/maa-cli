use std::{num::NonZeroU32, path::PathBuf};

use clap::{Parser, Subcommand, ValueEnum};
use clap_complete::{ArgValueCompleter, Shell};
use maa_config::task::TimeZone;
use maa_daemon::RunId;
use maa_types::ClientType;

use crate::{cleanup, config, log, run, tasks::Tasks};

#[derive(Parser)]
#[command(name = "maa", author, version = env!("MAA_VERSION"), about = "A tool for Arknights.")]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Command,
    /// Enable batch mode
    ///
    /// If there are some input parameters in the task file,
    /// some prompts will be displayed to ask for input.
    /// In batch mode, the prompts will be skipped,
    /// and parameters will be set to default values.
    #[arg(long, global = true)]
    pub(crate) batch: bool,
    #[command(flatten)]
    pub(crate) log: log::Args,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    /// Install maa maa_core and resources
    ///
    /// This command will install maa-core and resources
    /// by downloading prebuilt packages.
    /// Note: If the maa-core and resource are already installed,
    /// please update them by `maa-cli update`.
    /// Note: If you want to install maa-run, please use `maa-cli self install`.
    #[cfg(feature = "core_installer")]
    Install {
        #[command(flatten)]
        common: config::cli::maa_core::CommonArgs,
        /// Force to install even if the maa and resource already exists
        ///
        /// If the maa-core and resource already exists,
        /// we will not install them again by default.
        /// If you want to install them again, please use this flag.
        /// This flag is useful when the installation is failed,
        /// and you want to install them again.
        /// If you want to update the maa-core or resource,
        /// please use `maa-cli update` instead.
        #[arg(short, long)]
        force: bool,
    },
    /// Update maa maa_core and resources
    ///
    /// This command will update maa-core and resources
    /// by downloading prebuilt packages.
    /// If the version of maa-core is not newer,
    /// we will not update it.
    /// Note: If the maa-core and resource are not installed,
    /// please install them by `maa-cli install`.
    #[cfg(feature = "core_installer")]
    Update {
        #[command(flatten)]
        common: config::cli::maa_core::CommonArgs,
    },
    /// Manage maa-cli self
    ///
    /// This command is used to manage maa-cli self and maa-run.
    /// Note: If you want to install or update maa-core and resource,
    /// please use `maa-cli install` or `maa-cli update` instead.
    #[cfg(feature = "cli_installer")]
    #[command(subcommand, name = "self")]
    SelfC(SelfCommand),
    /// Hot update for resource
    ///
    /// Update MaaResource using Git or MirrorChyan.
    /// Note: the basic resource installed with maa-core will not be updated.
    ///
    /// Configure the resource source and credentials in cli.toml.
    HotUpdate,
    /// Print path of maa directories
    ///
    /// This command will print the path used by maa-cli.
    /// Some of these paths are used by maa-core and maa-run.
    Dir { dir: Dir },
    /// Print version of given component
    ///
    /// This command will print the version of given component.
    /// If no component is given, it will print the version of all components.
    Version {
        #[arg(default_value = "all")]
        component: Component,
    },
    /// Run a custom task
    ///
    /// All arguments will be passed to maa-run,
    /// type --help to get more information.
    /// The task is defined in the config directory of maa-cli,
    /// you can use `maa dir config` to get the path of config directory,
    /// and then create a directory named `tasks` in it.
    /// In the `tasks` directory, you can create a TOML or JSON file,
    /// to define a task. More information can be found in the README.
    /// You can also use `maa-cli list` to list all available tasks.
    Run {
        /// Name of the task to run
        ///
        /// The task name is the name of the task file without the extension.
        /// The task file must be in the `tasks` directory of the config directory.
        /// The task file must be in the TOML, YAML or JSON format.
        #[arg(add = ArgValueCompleter::new(Tasks::completer))]
        task: String,
        /// Answer a question of the task file in advance, e.g. `-S stage=1-7`
        ///
        /// The question is given by its `id`. This option can be repeated, and takes precedence
        /// over the answers in the task file. It requires config v2.
        #[arg(short = 'S', long, value_name = "ID=ANSWER", value_parser = parse_answer)]
        set: Vec<(String, String)>,
        #[command(flatten)]
        common: run::CommonArgs,
    },
    /// Startup Game and Enter Main Screen
    #[command(name = "startup")]
    StartUp {
        #[command(flatten)]
        common: run::CommonArgs,
    },
    /// Close game client
    #[command(name = "closedown")]
    CloseDown {
        #[command(flatten)]
        common: run::CommonArgs,
    },
    /// Start or stop the device that the game runs on, which is only supported for Waydroid
    #[command(subcommand)]
    Device(DeviceCommand),
    /// Save a screenshot as PNG, or write it to stdout with `-`
    Screencap {
        file: PathBuf,
        /// Name of the v2 profile, defaults to `default`
        #[arg(short, long)]
        profile: Option<String>,
    },
    /// Click a pixel of the 1280 × 720 screenshot
    Click {
        x: i32,
        y: i32,
        /// Name of the v2 profile, defaults to `default`
        #[arg(short, long)]
        profile: Option<String>,
    },
    /// Run fight task
    Fight {
        #[command(flatten)]
        params: run::preset::FightParams,
        #[command(flatten)]
        common: run::CommonArgs,
    },
    /// Run copilot task
    Copilot {
        #[command(flatten)]
        params: run::preset::CopilotParams,
        #[command(flatten)]
        common: run::CommonArgs,
    },
    /// Run SSSCopilot task
    #[command(name = "ssscopilot")]
    SSSCopilot {
        #[command(flatten)]
        params: run::preset::SSSCopilotParams,
        #[command(flatten)]
        common: run::CommonArgs,
    },
    /// Run Paradox Simulation copilot task
    #[command(name = "paradoxcopilot")]
    ParadoxCopilot {
        #[command(flatten)]
        params: run::preset::ParadoxCopilotParams,
        #[command(flatten)]
        common: run::CommonArgs,
    },
    /// Run rouge-like task
    Roguelike {
        #[command(flatten)]
        params: run::preset::RoguelikeParams,
        #[command(flatten)]
        common: run::CommonArgs,
    },
    /// Run Reclamation Algorithm task
    Reclamation {
        #[command(flatten)]
        params: run::preset::ReclamationParams,
        #[command(flatten)]
        common: run::CommonArgs,
    },
    /// Run the daemon in the foreground or manage it as a service for the current user
    #[command(subcommand)]
    Daemon(DaemonCommand),
    /// Run tasks every day at fixed local times
    #[command(subcommand)]
    Schedule(ScheduleCommand),
    /// List the active and most recent runs of the daemon
    Ps,
    /// Show the progress of a run of the daemon until it ends, and then its summary
    ///
    /// Ctrl-C only ends this command, and the run goes on.
    Watch {
        /// The ID of the run, which can be omitted if only one is active
        id: Option<RunId>,
    },
    /// Cancel runs of the daemon without closing the game
    Cancel {
        /// The IDs of the runs, which can be omitted if only one is active
        ids: Vec<RunId>,
    },
    /// Convert file format between TOML, YAML and JSON
    ///
    /// This command keeps the data structure unchanged and only converts serialization
    /// format between TOML, YAML and JSON.
    /// This is useful when you want to write your infrastructure configuration
    /// in TOML or YAML format, and use it in MaaCore, which only supports JSON format.
    ///
    /// To migrate from an external configuration model (e.g. MAA WPF GUI), use
    /// `maa migrate` instead. To install an existing maa-cli config into the config
    /// directory, use `maa import`.
    Convert {
        /// Path of the input file
        input: PathBuf,
        /// Path of the output file, if not specified, the output will be printed to stdout
        output: Option<PathBuf>,
        /// Format of the output file, can be one of "toml", "yaml" and "json"
        ///
        /// If not specified, the format will be guessed from the file extension of the output
        /// file. If output file is not specified, the output will be default to "json".
        #[arg(short, long)]
        format: Option<config::Filetype>,
    },
    /// Migrate configuration from config v1 or an external model into maa-cli config
    ///
    /// Unlike `convert` (same data structure, different format) and `import`
    /// (install an existing maa-cli config into the config directory), `migrate`
    /// remaps an external configuration model into maa-cli's config model.
    /// The migration may be lossy; skipped tasks and fields are summarized afterward.
    #[command(subcommand)]
    Migrate(MigrateCommand),
    /// Show stage activity of given client
    Activity {
        #[arg(default_value_t = ClientType::Official, ignore_case = true)]
        client: ClientType,
    },
    /// Get the remainder of given divisor and current date
    ///
    /// This is the `remainder` of a condition with this `divisor` that is met today.
    Remainder {
        /// The value of divisor
        divisor: NonZeroU32,
        /// Time zone of the date, `Local` or a UTC offset in hours
        ///
        /// By default, this is the game time for the client of the profile, where the day changes
        /// at 04:00. Without a profile of config v2, it is `Local`.
        #[arg(long, allow_negative_numbers = true)]
        timezone: Option<TimeZone>,
        /// Name of the profile whose client decides the game time
        #[arg(short, long, conflicts_with = "timezone")]
        profile: Option<String>,
    },
    /// Delete caches, logs and the files installed by maa-cli 0.7 that are no longer used
    Cleanup {
        /// What to delete
        #[arg(default_values = ["cli-cache", "core-cache", "debug", "old-install"])]
        targets: Vec<cleanup::CleanupTarget>,
    },
    /// List all available tasks
    List,
    /// Import configuration files from a local path or a remote URL
    ///
    /// This command allows you to import various types of configuration files into the `maa-cli`
    /// config directory. It can be used to add new tasks, profiles, and other configurations.
    #[command(verbatim_doc_comment)]
    Import(crate::config::import::ImportOptions),
    /// Initialize configurations for maa-cli
    Init {
        /// Name of the profile
        ///
        /// The name of the profile to initialize.
        /// If not specified, the default profile will be initialized.
        #[arg(short, long)]
        name: Option<PathBuf>,
        /// Format of the configuration file
        ///
        /// The type of the configuration file to save can be one of "toml", "yaml" and "json".
        /// If not specified, default to "toml".
        #[arg(short, long)]
        format: Option<config::Filetype>,
        /// Force to initialize even if the profile already exists
        #[arg(long)]
        force: bool,
    },
    /// Generate completion script for given shell
    Complete { shell: Shell },
    /// Generate man page
    Mangen {
        /// Path of the output file
        #[arg(long)]
        path: PathBuf,
    },
}

fn parse_answer(answer: &str) -> Result<(String, String), &'static str> {
    let (id, answer) = answer.split_once('=').ok_or("expected `ID=ANSWER`")?;
    Ok((id.to_owned(), answer.to_owned()))
}

#[derive(Subcommand)]
pub(crate) enum ScheduleCommand {
    /// Add or replace a daily schedule for `maa run <TASK> --batch`
    Add {
        #[arg(add = ArgValueCompleter::new(Tasks::completer))]
        task: String,
        /// Local time of day, repeat for more times
        #[arg(long, required = true, value_name = "HH:MM", value_parser = parse_time)]
        at: Vec<jiff::civil::Time>,
        /// Schedule name, defaults to the task name
        #[arg(long)]
        name: Option<String>,
        /// Additional arguments for `maa run`
        #[arg(last = true)]
        args: Vec<String>,
    },
    /// List schedules, times and commands
    List,
    /// Remove a schedule by name
    Remove { name: String },
}

fn parse_time(value: &str) -> Result<jiff::civil::Time, jiff::Error> {
    jiff::civil::Time::strptime("%H:%M", value)
}

#[derive(Subcommand)]
pub(crate) enum DaemonCommand {
    /// Run the daemon in the foreground
    ///
    /// The runs for each device are executed one after the other, and the device stays connected
    /// for a while. Without a daemon, every command connects to the device on its own.
    ///
    /// This requires profiles of config v2. Ctrl-C cancels all runs.
    Serve {
        /// Allow restart after an update. Use only with a service manager that restarts on success
        #[arg(long)]
        managed: bool,
        /// Close a device that was not used for this time in seconds
        ///
        /// Until then, the device stays connected if the last run has left the game open, so that
        /// the next command does not have to load MaaCore again. Other programs cannot use it in
        /// the meantime. Use 0 to close devices after every run.
        #[arg(long, value_name = "SECONDS", default_value_t = 300)]
        idle_timeout: u64,
    },
    #[command(flatten)]
    Service(ServiceCommand),
}

#[derive(Subcommand)]
pub(crate) enum ServiceCommand {
    /// Start the service now and at login, replacing any previous installation
    Install {
        /// Close idle devices after this many seconds, as in `maa daemon serve`
        #[arg(long, value_name = "SECONDS")]
        idle_timeout: Option<u64>,
    },
    /// Stop the service and remove it
    Uninstall,
    /// Start the installed service unless a daemon is already running
    Start,
    /// Stop the service until the next login or `maa daemon start`
    Stop,
    /// Restart the installed service
    Restart,
    /// Show whether the service is installed and the daemon is running
    Status,
}

#[derive(Subcommand)]
pub(crate) enum DeviceCommand {
    /// Start the device without the game
    Start {
        /// Name of the profile, default to `default`
        #[arg(short, long)]
        profile: Option<String>,
    },
    /// Stop the device, which also ends the game
    Stop {
        /// Name of the profile, default to `default`
        #[arg(short, long)]
        profile: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum MigrateCommand {
    /// Migrate a MAA WPF GUI profile TaskQueue into a task file of config v2
    ///
    /// Experimental: results may be inaccurate. Review the generated configuration before use.
    ///
    /// The input is typically a GUI-exported JSON profile. When multiple
    /// configurations exist, use `--profile-name` to select one.
    /// Disabled GUI tasks are kept with `params.enable = false` so they will
    /// not run until re-enabled manually.
    Wpf {
        /// Path of the input GUI profile
        input: PathBuf,
        /// Path of the output file; defaults to the input path with its extension replaced by
        /// .toml. The output file must not already exist.
        output: Option<PathBuf>,
        /// Select a named configuration when migrating a multi-profile GUI export
        #[arg(long = "profile-name")]
        profile_name: Option<String>,
        /// Override the custom infrastructure schedule JSON path in the WPF profile
        ///
        /// The WPF InfrastTask must already use custom scheduling (`Mode = Custom`
        /// or a non-empty `Filename`). Otherwise the command exits with an error.
        #[arg(long, value_name = "JSON")]
        custom_schedule: Option<PathBuf>,
    },
    /// Migrate a file of config v1 to config v2
    ///
    /// The original file is kept. Comments are not copied to the new file.
    #[command(subcommand)]
    V1(MigrateV1Command),
}

#[derive(Subcommand)]
pub(crate) enum MigrateV1Command {
    /// Migrate a profile
    ///
    /// Settings that config v1 does not have, such as the client, are listed for you to check.
    Profile {
        /// Path of the profile of config v1
        input: PathBuf,
        /// Path of the output file, which must not exist yet
        ///
        /// The format is decided by the extension. A different extension than the original is not
        /// enough, because maa-cli finds only one of the files with the same name.
        output: PathBuf,
    },
    /// Migrate a task file
    ///
    /// The settings that have to be in the profile are listed for you to check. If the file does
    /// something that config v2 cannot do, nothing is written.
    Task {
        /// Path of the task file of config v1
        input: PathBuf,
        /// Path of the output file, which must not exist yet
        ///
        /// The format is decided by the extension. A different extension than the original is not
        /// enough, because maa-cli finds only one of the files with the same name.
        output: PathBuf,
    },
}

#[cfg(feature = "cli_installer")]
#[derive(Subcommand)]
#[command(name = "self")]
pub(crate) enum SelfCommand {
    /// Update maa-cli self
    ///
    /// This command will download prebuilt binary of maa-cli,
    /// and install them to it current directory.
    Update {
        #[command(flatten)]
        common: config::cli::maa_cli::CommonArgs,
        /// Install the version of the selected channel even if it is older
        ///
        /// By default, maa-cli is only updated when the channel has a newer version.
        /// With this flag, an older version is installed as well (downgrade),
        /// e.g. to switch from nightly back to stable.
        /// Nothing is done if the versions are the same.
        #[arg(long)]
        force: bool,
    },
}

#[derive(ValueEnum, Clone, Default)]
pub(crate) enum Component {
    #[default]
    All,
    #[value(alias("cli"))]
    MaaCLI,
    #[value(alias("core"))]
    MaaCore,
}

#[derive(ValueEnum, Clone)]
pub(crate) enum Dir {
    /// Directory of maa-cli's data
    Data,
    /// Directory of MaaCore's library, which changes with every update
    #[value(alias("lib"))]
    Library,
    /// Directory of maa-cli's config
    Config,
    /// Directory of maa-cli's cache
    Cache,
    /// Directory of MaaCore's resource, which changes with every update
    Resource,
    /// Directory of the installed MaaResource, which changes with every update
    HotUpdate,
    /// Directory of maa-cli's log
    Log,
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
pub(crate) fn parse_from<I, T>(args: I) -> Cli
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString> + Clone,
{
    Cli::parse_from(args)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod test {
    use std::path::Path;

    use super::*;

    #[macro_export]
    macro_rules! assert_matches {
        ($value:expr, $pattern:pat $(if $guard:expr)? $(,)?) => {
            assert!(matches!($value, $pattern $(if $guard)?))
        };
    }

    #[test]
    fn batch() {
        assert!(!parse_from(["maa", "list"]).batch);
        assert!(parse_from(["maa", "list", "--batch"]).batch);
    }

    #[cfg(feature = "core_installer")]
    #[test]
    fn install() {
        assert_matches!(parse_from(["maa", "install"]).command, Command::Install {
            common: config::cli::maa_core::CommonArgs { .. },
            force: false,
        });

        assert_matches!(
            parse_from(["maa", "install", "beta"]).command,
            Command::Install {
                common: config::cli::maa_core::CommonArgs {
                    channel: Some(config::cli::maa_core::Channel::Beta),
                    ..
                },
                ..
            }
        );

        assert_matches!(
            parse_from(["maa", "install", "--no-resource"]).command,
            Command::Install {
                common: config::cli::maa_core::CommonArgs {
                    no_resource: true,
                    ..
                },
                ..
            }
        );

        assert_matches!(
            parse_from(["maa", "install", "-t5"]).command,
            Command::Install {
                common: config::cli::maa_core::CommonArgs {
                    test_time: Some(5),
                    ..
                },
                ..
            }
        );

        assert_matches!(
            parse_from(["maa", "install", "--test-time", "5"]).command,
            Command::Install {
                common: config::cli::maa_core::CommonArgs {
                    test_time: Some(5),
                    ..
                },
                ..
            }
        );

        assert_matches!(
            parse_from(["maa", "install", "--api-url", "url"]).command,
            Command::Install {
                common: config::cli::maa_core::CommonArgs {
                    api_url: Some(url),
                    ..
                },
                ..
            } if url == "url"
        );

        assert!(matches!(
            parse_from(["maa", "install", "--force"]).command,
            Command::Install { force: true, .. }
        ));
    }

    #[cfg(feature = "core_installer")]
    #[test]
    fn update() {
        assert_matches!(parse_from(["maa", "update"]).command, Command::Update {
            common: config::cli::maa_core::CommonArgs { .. },
        });
    }

    #[cfg(feature = "cli_installer")]
    #[test]
    fn self_command() {
        assert_matches!(
            parse_from(["maa", "self", "update"]).command,
            Command::SelfC(SelfCommand::Update { .. })
        );

        assert_matches!(
            parse_from(["maa", "self", "update", "beta"]).command,
            Command::SelfC(SelfCommand::Update {
                common: config::cli::maa_cli::CommonArgs {
                    channel: Some(config::cli::maa_cli::Channel::Beta),
                    ..
                },
                ..
            })
        );

        assert_matches!(
            parse_from(["maa", "self", "update", "alpha"]).command,
            Command::SelfC(SelfCommand::Update {
                common: config::cli::maa_cli::CommonArgs {
                    channel: Some(config::cli::maa_cli::Channel::Nightly),
                    ..
                },
                ..
            })
        );

        assert_matches!(
            parse_from(["maa", "self", "update"]).command,
            Command::SelfC(SelfCommand::Update { force: false, .. })
        );

        assert_matches!(
            parse_from(["maa", "self", "update", "stable", "--force"]).command,
            Command::SelfC(SelfCommand::Update {
                common: config::cli::maa_cli::CommonArgs {
                    channel: Some(config::cli::maa_cli::Channel::Stable),
                    ..
                },
                force: true,
            })
        );

        assert_matches!(
            parse_from(["maa", "self", "update", "--api-url", "url"]).command,
            Command::SelfC(
                SelfCommand::Update {
                    common: config::cli::maa_cli::CommonArgs {
                        api_url: Some(url),
                        ..
                    },
                    ..
                }
            ) if url == "url"
        );
    }

    #[test]
    fn dir() {
        assert_matches!(parse_from(["maa", "dir", "data"]).command, Command::Dir {
            dir: Dir::Data
        });
        assert_matches!(
            parse_from(["maa", "dir", "library"]).command,
            Command::Dir { dir: Dir::Library }
        );
        assert_matches!(parse_from(["maa", "dir", "lib"]).command, Command::Dir {
            dir: Dir::Library
        });
        assert_matches!(parse_from(["maa", "dir", "config"]).command, Command::Dir {
            dir: Dir::Config
        });
        assert_matches!(parse_from(["maa", "dir", "cache"]).command, Command::Dir {
            dir: Dir::Cache
        });
        assert_matches!(
            parse_from(["maa", "dir", "resource"]).command,
            Command::Dir { dir: Dir::Resource }
        );
        assert_matches!(
            parse_from(["maa", "dir", "hot-update"]).command,
            Command::Dir {
                dir: Dir::HotUpdate
            }
        );
        assert_matches!(parse_from(["maa", "dir", "log"]).command, Command::Dir {
            dir: Dir::Log
        });
    }

    #[test]
    fn version() {
        assert_matches!(parse_from(["maa", "version"]).command, Command::Version {
            component: Component::All
        });
        assert_matches!(
            parse_from(["maa", "version", "all"]).command,
            Command::Version {
                component: Component::All
            }
        );
        assert_matches!(
            parse_from(["maa", "version", "maa-cli"]).command,
            Command::Version {
                component: Component::MaaCLI
            }
        );
        assert_matches!(
            parse_from(["maa", "version", "cli"]).command,
            Command::Version {
                component: Component::MaaCLI
            }
        );
        assert_matches!(
            parse_from(["maa", "version", "maa-core"]).command,
            Command::Version {
                component: Component::MaaCore
            }
        );
        assert_matches!(
            parse_from(["maa", "version", "core"]).command,
            Command::Version {
                component: Component::MaaCore
            }
        );
    }

    #[test]
    fn run() {
        assert_matches!(
            parse_from(["maa", "run", "task"]).command,
            Command::Run {
                task,
                set,
                common: run::CommonArgs { .. },
            } if task == "task" && set.is_empty()
        );

        assert_matches!(
            parse_from(["maa", "run", "task", "-S", "stage=1-7", "--set", "name=a=b"]).command,
            Command::Run { set, .. }
                if set == [("stage", "1-7"), ("name", "a=b")].map(|(id, answer)| (id.to_owned(), answer.to_owned()))
        );
        assert!(
            <Cli as clap::Parser>::try_parse_from(["maa", "run", "task", "--set", "stage"])
                .is_err()
        );

        assert!(matches!(
            parse_from(["maa", "run", "task", "-a", "addr"]).command,
            Command::Run {
                task,
                common: run::CommonArgs {
                    addr: Some(addr),
                    ..
                },
                ..
            } if task == "task" && addr == "addr"
        ));
        assert!(matches!(
            parse_from(["maa", "run", "task", "--addr", "addr"]).command,
            Command::Run {
                task,
                common: run::CommonArgs {
                    addr: Some(addr),
                    ..
                },
                ..
            } if task == "task" && addr == "addr"
        ));

        assert!(matches!(
            parse_from(["maa", "run", "task", "--user-resource"]).command,
            Command::Run {
                task,
                common: run::CommonArgs {
                    user_resource: true,
                    ..
                },
                ..
            } if task == "task"
        ));
    }

    #[test]
    fn convert() {
        assert_matches!(
            parse_from(["maa", "convert", "input.toml"]).command,
            Command::Convert {
                input,
                output: None,
                format: None,
            } if input == Path::new("input.toml")
        );

        assert_matches!(
            parse_from(["maa", "convert", "input.toml", "output.json"]).command,
            Command::Convert {
                output: Some(output),
                ..
            } if output == Path::new("output.json")
        );

        assert_matches!(
            parse_from(["maa", "convert", "input.toml", "--format", "json"]).command,
            Command::Convert {
                format: Some(config::Filetype::Json),
                ..
            }
        );

        assert_matches!(
            parse_from(["maa", "convert", "input.toml", "output.json", "-fy"]).command,
            Command::Convert {
                output: Some(output),
                format: Some(config::Filetype::Yaml),
                ..
            } if output == Path::new("output.json")
        );
    }

    #[test]
    fn migrate() {
        assert_matches!(
            parse_from(["maa", "migrate", "wpf", "profile.json"]).command,
            Command::Migrate(MigrateCommand::Wpf {
                input,
                output: None,
                profile_name: None,
                custom_schedule: None,
            }) if input == Path::new("profile.json")
        );

        assert_matches!(
            parse_from([
                "maa",
                "migrate",
                "wpf",
                "profile.json",
                "tasks.toml",
                "--profile-name",
                "Default"
            ])
            .command,
            Command::Migrate(MigrateCommand::Wpf {
                input,
                output: Some(output),
                profile_name: Some(config),
                custom_schedule: None,
            }) if input == Path::new("profile.json")
                && output == Path::new("tasks.toml")
                && config == "Default"
        );

        assert_matches!(
            parse_from([
                "maa",
                "migrate",
                "wpf",
                "profile.json",
                "--custom-schedule",
                "plan.json"
            ])
            .command,
            Command::Migrate(MigrateCommand::Wpf {
                custom_schedule: Some(schedule),
                ..
            }) if schedule == Path::new("plan.json")
        );
    }

    #[test]
    fn migrate_wpf_help_describes_default_output_path() {
        let help = match Cli::try_parse_from(["maa", "migrate", "wpf", "--help"]) {
            Err(error) => {
                assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
                error.to_string()
            }
            Ok(_) => panic!("--help should stop argument parsing"),
        };

        assert!(help.contains("defaults to the input path"), "{help}");
        assert!(!help.contains("printed to stdout"), "{help}");
    }

    #[test]
    fn activity() {
        assert_matches!(parse_from(["maa", "activity"]).command, Command::Activity {
            client: ClientType::Official,
        });

        assert_matches!(
            parse_from(["maa", "activity", "YoStarEN"]).command,
            Command::Activity {
                client: ClientType::YoStarEN,
            }
        );

        for name in ["txwy", "Txwy"] {
            assert_matches!(
                parse_from(["maa", "activity", name]).command,
                Command::Activity {
                    client: ClientType::Txwy,
                }
            );
        }
    }

    #[test]
    fn remainder() {
        assert_matches!(
            parse_from(["maa", "remainder", "3"]).command,
            Command::Remainder {
                divisor,
                timezone: None,
                profile: None,
            } if divisor.get() == 3
        );

        assert_matches!(
            parse_from(["maa", "remainder", "3", "--timezone", "-11"]).command,
            Command::Remainder {
                timezone: Some(TimeZone::Utc(-11)),
                ..
            }
        );

        assert_matches!(
            parse_from(["maa", "remainder", "3", "-p", "global"]).command,
            Command::Remainder { profile: Some(profile), .. } if profile == "global"
        );
    }

    #[test]
    fn cleanup() {
        use cleanup::CleanupTarget::*;
        assert_matches!(
            parse_from(["maa", "cleanup"]).command,
            Command::Cleanup { targets } if targets == vec![CliCache, CoreCache, Debug, OldInstall]
        );

        assert_matches!(
            parse_from(["maa", "cleanup", "log"]).command,
            Command::Cleanup { targets } if targets == vec![Log]
        );

        assert_matches!(
            parse_from(["maa", "cleanup", "cli-cache", "log"]).command,
            Command::Cleanup { targets } if targets == vec![CliCache, Log]
        );
    }

    #[test]
    fn list() {
        assert_matches!(parse_from(["maa", "list"]).command, Command::List);
    }

    #[test]
    fn import() {
        assert_matches!(
            parse_from(["maa", "import", "path"]).command,
            Command::Import(config::import::ImportOptions {
                ref src,
                name: None,
                force: false,
                config_type: config::import::ConfigType::Task,
            }) if src == "path"
        );

        assert_matches!(
            parse_from(["maa", "import", "path", "--force"]).command,
            Command::Import(config::import::ImportOptions {
                ref src,
                name: None,
                force: true,
                config_type: config::import::ConfigType::Task,
            }) if src == "path"
        );

        assert_matches!(
            parse_from(["maa", "import", "path", "-t", "cli"]).command,
            Command::Import(config::import::ImportOptions {
                ref src,
                name: None,
                force: false,
                config_type: config::import::ConfigType::Cli,
            }) if src == "path"
        );

        assert_matches!(
            parse_from(["maa", "import", "path", "-n", "custom", "-f", "-t", "profile"]).command,
            Command::Import(config::import::ImportOptions {
                ref src,
                name: Some(ref name),
                force: true,
                config_type: config::import::ConfigType::Profile,
            }) if src == "path" && name == "custom"
        );
    }

    #[test]
    fn init() {
        assert_matches!(parse_from(["maa", "init"]).command, Command::Init {
            name: None,
            format: None,
            force: false,
        });

        assert_matches!(
            parse_from(["maa", "init", "--name", "name"]).command,
            Command::Init {
                name: Some(name),
                ..
            } if name == Path::new("name")
        );

        assert_matches!(
            parse_from(["maa", "init", "--format", "yaml"]).command,
            Command::Init {
                format: Some(config::Filetype::Yaml),
                ..
            }
        );

        assert_matches!(parse_from(["maa", "init", "-ft"]).command, Command::Init {
            format: Some(config::Filetype::Toml),
            ..
        });

        assert_matches!(
            parse_from(["maa", "init", "--force"]).command,
            Command::Init { force: true, .. }
        );
    }

    #[test]
    fn complete() {
        assert_matches!(
            parse_from(["maa", "complete", "bash"]).command,
            Command::Complete { shell: Shell::Bash }
        );
    }

    #[test]
    fn mangen() {
        let pb = PathBuf::from(".");
        assert_matches!(
            parse_from(["maa", "mangen", "--path", "."]).command,
            Command::Mangen { path } if path == pb
        );
    }
}
