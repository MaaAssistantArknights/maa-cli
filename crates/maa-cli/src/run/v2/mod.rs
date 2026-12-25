//! Commands with a profile of config v2.
//!
//! This finds and reads the files, asks the questions and shows the progress. The rest is up to
//! `maa-config` and `maa-executor`.

mod follow;
mod preview;
mod summary;

use std::{
    io::IsTerminal,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use follow::Interrupt;
use jiff::Timestamp;
use log::warn;
use maa_config::{
    mask,
    profile::{Installation, Overrides, Profile},
    task::{AccountTasks, EvaluateArgs, EvaluatedTask, TaskFile, TaskOutcome, sessions},
};
use maa_dirs::MAA_CORE_LIB;
use maa_executor::{AutoReconnect, Device, DeviceSpec, Executor, Launcher, RunPlan};
use maa_question::Resolver;
use maa_snapshot::Snapshot;
use maa_types::TaskType;
use serde::Deserialize;
use serde_json::Value;
use tokio::select;

use super::{
    CommonArgs,
    preset::{Preset, PresetContext},
};
use crate::{
    activity,
    config::{
        FromFile,
        asst::{ResourceConfig, migrate_legacy_tasks_json},
        find_config_file,
        task::ClientType,
    },
    context::AppContext,
    installer::{self, core_files::CoreFiles, resource::MaaResource},
};

/// The argument for running `maa` as the process that MaaCore is loaded in.
pub const WORKER: &str = "worker";

/// Returns whether a file has any other version than 1, which is the default.
///
/// Parsing it as v2 rejects unknown versions.
pub fn is_v2(path: &Path) -> Result<bool> {
    #[derive(Deserialize)]
    struct Versioned {
        version: Option<Value>,
    }

    let file = Versioned::from_file(path);
    let file = file.with_context(|| format!("Failed to read {}", path.display()))?;
    Ok(file.version.is_some_and(|version| version != 1))
}

/// Finds the file of the selected profile.
fn find_profile(app: &AppContext, args: &CommonArgs) -> Result<PathBuf> {
    let name = args.profile.as_deref().unwrap_or("default");
    let dir = app.dirs().config().join("profiles");
    find_config_file(dir.join(name))
        .with_context(|| format!("There is no profile `{name}` in {}", dir.display()))
}

/// Everything that a command with a profile of config v2 depends on.
pub struct Runner<'a> {
    app: &'a AppContext,
    args: &'a CommonArgs,
    /// The profile, including the options of the command line.
    profile: Profile,
}

impl<'a> Runner<'a> {
    /// Loads the selected profile, or returns an error if it does not use config v2.
    pub fn new(app: &'a AppContext, args: &'a CommonArgs) -> Result<Self> {
        if let Some(runner) = Self::find(app, args)? {
            return Ok(runner);
        }
        bail!(
            "The profile {} uses config v1, but config v2 is required",
            find_profile(app, args)?.display()
        )
    }

    /// Loads the selected profile.
    ///
    /// Returns `None` if it uses config v1 or does not exist.
    pub fn find(app: &'a AppContext, args: &'a CommonArgs) -> Result<Option<Self>> {
        let Ok(path) = find_profile(app, args) else {
            return Ok(None);
        };
        if !is_v2(&path)? {
            return Ok(None);
        }

        let load = || {
            let mut profile = Profile::from_file(&path)?;
            profile.apply(Overrides {
                address: args.addr.clone(),
                user_resource: args.user_resource,
                auto_reconnect: args.no_auto_reconnect.then_some(AutoReconnect::Never),
            })?;
            anyhow::Ok(profile)
        };
        let profile =
            load().with_context(|| format!("Failed to load profile {}", path.display()))?;
        Ok(Some(Self { app, args, profile }))
    }

    /// Runs a task file.
    pub fn run_file(&self, path: &Path, answers: &[(String, String)]) -> Result<()> {
        let context = || format!("Failed to load task file {}", path.display());
        let file = TaskFile::from_file(path).with_context(context)?;
        // The conditions may depend on the current activities.
        self.update_resources()?;

        let client: ClientType = self.profile.task_context().client_type.to_str().parse()?;
        let now = Timestamp::now();
        let mut resolver = if self.app.batch() || !std::io::stdin().is_terminal() {
            Resolver::batch()
        } else {
            Resolver::stdio()
        };
        let args = EvaluateArgs {
            context: self.profile.task_context(),
            now,
            is_side_story_open: &|| Ok(activity::is_side_story_open(client, now)?),
            answers: &answers.iter().cloned().collect(),
            config_dir: self.app.dirs().config(),
        };
        let accounts = file.evaluate(&args, &mut resolver).with_context(context)?;
        let plan = self
            .profile
            .run_plan(sessions(&accounts), file.close_game());
        self.run(&self.files()?, &accounts, plan)
    }

    /// Runs the task of a preset command.
    ///
    /// Only `maa startup` starts the environment, and nothing is closed afterwards.
    pub fn run_preset(&self, preset: impl Preset) -> Result<()> {
        let kind = preset.to_task_type();
        let overlays = self.app.dirs().config().join("overlays");
        if let Some(overlay) = find_config_file(overlays.join(kind.to_str().to_lowercase())) {
            // It may contain a limit, for example on the use of potions.
            bail!(
                "{} has no effect any more, please remove it",
                overlay.display()
            );
        }

        self.update_resources()?;
        let files = self.files()?;
        let cx = PresetContext {
            app: self.app,
            resources: &files.resources,
        };
        let Value::Object(mut params) = preset.into_parameters(&cx)? else {
            bail!("The parameters of a task must be an object");
        };
        let context = self.profile.task_context();
        context.fill(kind, &mut params);
        let account = context.account.as_deref().map(mask);
        let accounts = [AccountTasks {
            account: account.filter(|_| kind == TaskType::StartUp),
            tasks: vec![EvaluatedTask {
                name: None,
                kind,
                outcome: TaskOutcome::Planned {
                    params,
                    overrides: Vec::new(),
                    answers: Vec::new(),
                },
            }],
        }];
        let mut plan = self.profile.run_plan(sessions(&accounts), false);
        plan.start_env &= kind == TaskType::StartUp;
        self.run(&files, &accounts, plan)
    }

    /// Stops the environment of the device, which also closes the game.
    pub fn stop_env(&self) -> Result<()> {
        if self.args.dry_run {
            println!("Stop the environment");
            return Ok(());
        }
        self.with_device(&self.files()?, async |device, interrupt| {
            select! {
                result = device.stop_env() => Ok(result?),
                () = interrupt.wait() => bail!("Interrupted by user!"),
            }
        })
    }

    fn run(&self, files: &Files, accounts: &[AccountTasks], plan: RunPlan) -> Result<()> {
        let sessions = plan.sessions.iter();
        let tasks = sessions.flat_map(|session| session.setup.iter().chain(&session.tasks));
        let kinds: Vec<_> = tasks.map(|task| task.kind).collect();
        if self.profile.task_context().account.is_some()
            && kinds.iter().any(|kind| *kind != TaskType::CloseDown)
            && !kinds.contains(&TaskType::StartUp)
        {
            warn!("Using the current account of the game, which may not be the one of the profile");
        }

        if self.args.dry_run {
            print!("{}", preview::Preview {
                accounts,
                plan: &plan
            });
            return Ok(());
        }
        if kinds.is_empty() {
            println!("All tasks are skipped");
            return Ok(());
        }

        let logger = follow::logger(self.app.http()?);
        self.with_device(files, async |device, interrupt| {
            let (run, events) = device.run(plan)?;
            let status = follow::follow(&run, events, interrupt, &logger).await;
            if !self.args.no_summary {
                print!("{}", summary::Summary::new(&status));
            }
            follow::result(&status)
        })
    }

    fn with_device(
        &self,
        files: &Files,
        operation: impl AsyncFnOnce(&mut Device, &Interrupt) -> Result<()>,
    ) -> Result<()> {
        let spec = self.device_spec(files)?;
        let program = std::env::current_exe().context("Failed to find the program of maa")?;
        let executor = Executor {
            launcher: Launcher::new(program, [WORKER]),
            state_dir: self.app.dirs().state().to_owned(),
            agent: self.app.http()?.clone(),
        };
        let interrupt = Interrupt::register()?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .context("Failed to start the async runtime")?;
        runtime.block_on(async {
            let mut device = executor.open(spec)?;
            let result = operation(&mut device, &interrupt).await;
            interrupt.exit_on_next_signal();
            device.close().await;
            result
        })
    }

    /// Returns the device to use, which refers to `files`.
    fn device_spec(&self, files: &Files) -> Result<DeviceSpec> {
        let Files {
            core,
            maa_resource,
            resources,
        } = files;
        if core.resource().is_none() {
            bail!("The resources of MaaCore are missing, please run `maa install`");
        }
        let library = match core.library() {
            Some(dir) => dir.join(MAA_CORE_LIB),
            // The system searches for it.
            None => MAA_CORE_LIB.into(),
        };
        let snapshots = [
            core.snapshot(),
            maa_resource.as_ref().and_then(MaaResource::snapshot),
        ];
        let spec = self.profile.device_spec(Installation {
            library,
            resources: resources.clone(),
            locks: snapshots
                .into_iter()
                .flatten()
                .map(Snapshot::lock_path)
                .collect(),
        })?;
        for dir in &spec.core.resources {
            let hot_update = self.app.dirs().hot_update_resource();
            migrate_legacy_tasks_json(&dir.join("resource"), hot_update)?;
        }
        Ok(spec)
    }

    fn update_resources(&self) -> Result<()> {
        if self.args.dry_run {
            return Ok(());
        }
        installer::hot_update::update(self.app)?;
        installer::resource::update(self.app, true)
    }

    fn files(&self) -> Result<Files> {
        Files::find(self.app, self.profile.uses_user_resource())
    }
}

/// The installed files, which stay on disk until this is dropped.
pub struct Files {
    core: CoreFiles,
    maa_resource: Option<MaaResource>,
    /// The `resource` directories, later ones override earlier ones.
    pub resources: Vec<PathBuf>,
}

impl Files {
    pub fn find(app: &AppContext, user_resource: bool) -> Result<Self> {
        let core = CoreFiles::find(app.dirs())?;
        let maa_resource = installer::resource::installed(app)?;
        let mut config = ResourceConfig::default();
        if user_resource {
            config.use_user_resource();
        }
        let resources = config.resolve(app.dirs(), core.resource(), maa_resource.as_ref());
        Ok(Self {
            resources: resources.base_dirs().to_vec(),
            core,
            maa_resource,
        })
    }
}
