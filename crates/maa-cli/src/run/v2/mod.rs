//! Commands with a profile of config v2.
//!
//! This finds and reads the files, asks the questions and shows the progress. The rest is up to
//! `maa-config` and `maa-executor`.

mod follow;
mod messages;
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
use maa_executor::{AutoReconnect, Device, DeviceSpec, Env, Executor, Finish, Login, RunPlan};
use maa_question::Resolver;
use maa_snapshot::Snapshot;
use maa_types::{ClientType, TaskType};
use serde_json::Value;
use tokio::select;

use super::{
    CommonArgs, Files, migrate_legacy_tasks_json,
    preset::{Preset, PresetContext},
};
use crate::{
    activity,
    config::{FromFile, find_config_file, is_v2, read_version},
    context::AppContext,
    installer::{self, resource::MaaResource},
    worker,
};

/// Finds the file of the selected profile.
fn find_profile(app: &AppContext, args: &CommonArgs) -> Result<PathBuf> {
    let name = args.profile.as_deref().unwrap_or("default");
    let dir = app.dirs().config().join("profiles");
    find_config_file(dir.join(name)).with_context(|| {
        format!(
            "There is no profile `{name}` in {}, create one with `maa init`",
            dir.display()
        )
    })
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
            "The profile {} uses config v1, but config v2 is required. Convert it with `maa \
             migrate v1 profile`",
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
        if !is_v2(&read_version(&path)?) {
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

    /// Returns the client of the profile.
    pub fn client_type(&self) -> ClientType {
        self.profile.task_context().client_type
    }

    /// Runs a task file.
    pub fn run_file(&self, path: &Path, answers: &[(String, String)]) -> Result<()> {
        let context = || format!("Failed to load task file {}", path.display());
        let file = TaskFile::from_file(path).with_context(context)?;
        // The conditions may depend on the current activities.
        self.update_resources()?;

        let client = self.client_type();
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
        for id in args.answers.keys() {
            if !accounts.iter().any(|account| account.uses_answer(id)) {
                warn!(
                    "The answer to `{id}` is not used, because its task is skipped or an override \
                     sets the parameter"
                );
            }
        }
        let sessions = sessions(&accounts);
        let plan = self
            .profile
            .run_plan(sessions, file.start_game(), file.close_game());
        self.run(&self.files()?, &accounts, plan)
    }

    /// Starts the game and logs in, after starting the environment if necessary.
    pub fn start_game(&self) -> Result<()> {
        self.check_overlay(TaskType::StartUp)?;
        self.update_resources()?;
        let account = self.profile.task_context().account.clone();
        let accounts = [AccountTasks {
            account: account.as_deref().map(mask),
            login: Some(Login { account }),
            tasks: Vec::new(),
        }];
        let plan = self.profile.run_plan(sessions(&accounts), true, false);
        self.run(&self.files()?, &accounts, plan)
    }

    /// Closes the game, which is not running if the environment is not running either.
    pub fn close_game(&self) -> Result<()> {
        self.check_overlay(TaskType::CloseDown)?;
        if self.args.dry_run {
            println!("Close the game");
            return Ok(());
        }
        let plan = RunPlan {
            finish: Finish::CloseGame,
            ..self.profile.run_plan(Vec::new(), false, false)
        };
        // This does not depend on the latest resources, so it also works offline.
        self.with_device(&self.files()?, async |device, interrupt| {
            if !device.is_env_running().await? {
                println!("The game is not running");
                return Ok(());
            }
            self.execute(device, plan, interrupt).await
        })
    }

    /// Runs the task of a preset command in the game as it is.
    pub fn run_preset(&self, preset: impl Preset) -> Result<()> {
        let kind = preset.to_task_type();
        self.check_overlay(kind)?;
        self.update_resources()?;
        let files = self.files()?;
        let cx = PresetContext {
            app: self.app,
            resources: &files.resources,
        };
        let Value::Object(mut params) = preset.into_parameters(&cx)? else {
            bail!("The parameters of a task must be an object");
        };
        self.profile.task_context().fill(kind, &mut params);
        let accounts = [AccountTasks {
            account: None,
            login: None,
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
        let plan = self.profile.run_plan(sessions(&accounts), false, false);
        self.run(&files, &accounts, plan)
    }

    /// Returns an error if there are parameters for the command that would be ignored, because they
    /// may contain a limit, for example on the use of potions.
    fn check_overlay(&self, kind: TaskType) -> Result<()> {
        let overlays = self.app.dirs().config().join("overlays");
        if let Some(overlay) = find_config_file(overlays.join(kind.to_str().to_lowercase())) {
            bail!(
                "{} has no effect any more, please remove it",
                overlay.display()
            );
        }
        Ok(())
    }

    /// Stops the environment of the device, which also closes the game.
    pub fn stop_env(&self) -> Result<()> {
        if self.profile.env() != Some(Env::Waydroid) {
            bail!("`--runtime` is only for Waydroid, use `maa closedown` to close the game");
        }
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
        if self.profile.task_context().account.is_some()
            && plan.sessions.iter().any(|session| session.login.is_none())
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
        if plan.sessions.is_empty() {
            println!("All tasks are skipped");
            return Ok(());
        }
        self.with_device(files, async |device, interrupt| {
            self.execute(device, plan, interrupt).await
        })
    }

    async fn execute(
        &self,
        device: &mut Device,
        plan: RunPlan,
        interrupt: &Interrupt,
    ) -> Result<()> {
        let (run, events) = device.run(plan)?;
        let status = follow::follow(&run, events, interrupt).await;
        if !self.args.no_summary && !status.sessions.is_empty() {
            print!("{}", summary::Summary::new(&status));
        }
        follow::result(&status)
    }

    fn with_device(
        &self,
        files: &Files,
        operation: impl AsyncFnOnce(&mut Device, &Interrupt) -> Result<()>,
    ) -> Result<()> {
        let spec = self.device_spec(files)?;
        let executor = Executor {
            launcher: worker::launcher()?,
            state_dir: self.app.dirs().state().to_owned(),
            agent: self.app.http()?.clone(),
        };
        let interrupt = Interrupt::register()?;
        worker::block_on(async {
            let mut device = executor.open(spec)?;
            let result = operation(&mut device, &interrupt).await;
            interrupt.exit_on_next_signal();
            device.close().await;
            result
        })?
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
        let snapshots = [
            core.snapshot(),
            maa_resource.as_ref().and_then(MaaResource::snapshot),
        ];
        let spec = self.profile.device_spec(Installation {
            library: core.library_file(),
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
