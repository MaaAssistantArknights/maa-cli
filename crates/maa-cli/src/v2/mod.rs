//! Commands with a profile of config v2.
//!
//! This reads the config files and asks all questions. Everything else is done by
//! [`maa_daemon`], which currently runs inside this process.

mod follow;
mod preview;
mod summary;

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, bail};
use jiff::Timestamp;
use log::{info, warn};
use maa_config::{
    profile::{Installation, Overrides, Profile},
    task::{Evaluated, TaskFile},
};
use maa_daemon::{Daemon, DeviceSpec, RunId, RunPlan, SessionPlan, Target, TaskPlan};
use maa_dirs::{Ensure, MAA_CORE_LIB};
use maa_resource::UpdateMode;
use maa_types::TaskType;

use crate::{
    App, activity,
    config::{FromFile, asst::migrate_legacy_tasks_json, find_config_file},
    run::{CommonArgs, preset::IntoTaskConfig},
};

const IDLE_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// The part of a config file that tells its format. Files without a version use v1.
#[derive(serde::Deserialize)]
struct Versioned {
    #[serde(default = "first_version")]
    version: u64,
}

fn first_version() -> u64 {
    1
}

/// Whether a config file is in the format of v2. Newer versions are rejected when it is parsed.
fn is_v2(path: &Path) -> Result<bool> {
    let file =
        Versioned::from_file(path).with_context(|| format!("Failed to read {}", path.display()))?;
    Ok(file.version != 1)
}

/// A profile together with the options of the command line.
pub(crate) struct SelectedProfile {
    name: String,
    profile: Profile,
}

impl App {
    /// Get the selected profile, or `None` if it uses config v1.
    fn v2_profile(&self, args: &CommonArgs) -> Result<Option<SelectedProfile>> {
        let name = args.profile.as_deref().unwrap_or("default");
        let Some(path) = find_config_file(self.dirs().config().join("profiles").join(name)) else {
            return Ok(None);
        };
        if !is_v2(&path)? {
            return Ok(None);
        }

        let context = || format!("Failed to load profile {}", path.display());
        let mut profile = Profile::from_file(&path).with_context(context)?;
        profile
            .apply(Overrides {
                address: args.addr.clone(),
                user_resource: args.user_resource,
                no_auto_reconnect: args.no_auto_reconnect,
            })
            .with_context(context)?;
        Ok(Some(SelectedProfile {
            name: name.to_owned(),
            profile,
        }))
    }

    /// `answers` are the arguments of `--set`, each in the form of `id=answer`.
    pub(crate) fn run_file(self, task: &str, args: CommonArgs, answers: &[String]) -> Result<()> {
        let path = self
            .dirs()
            .abs_config(task, Some("tasks"))
            .unwrap_or_else(|| task.into());
        let path = find_config_file(&path).unwrap_or(path);
        let profile = self.v2_profile(&args)?;

        // A missing file is reported by the code for the version of the profile.
        let is_v2 = if path.exists() {
            is_v2(&path)?
        } else {
            profile.is_some()
        };
        match (is_v2, profile) {
            (true, Some(profile)) => self.run_v2_file(&path, &profile, &args, answers),
            (false, None) => {
                if !answers.is_empty() {
                    bail!("`--set` requires a task file and a profile of version 2");
                }
                if self.batch {
                    maa_task_params_v1::userinput::enable_batch_mode();
                }
                self.run_custom(task, args)
            }
            (true, None) => bail!(
                "The task file {} uses config v2, but the profile does not",
                path.display()
            ),
            (false, Some(profile)) => bail!(
                "The profile `{}` uses config v2, but the task file {} does not",
                profile.name,
                path.display()
            ),
        }
    }

    fn run_v2_file(
        &self,
        path: &Path,
        selected: &SelectedProfile,
        args: &CommonArgs,
        answers: &[String],
    ) -> Result<()> {
        let context = || format!("Failed to load task file {}", path.display());
        let file = TaskFile::from_file(path).with_context(context)?;
        let answers = parse_answers(answers)?;
        if !args.dry_run {
            // Conditions may depend on the activities of the game.
            self.hot_update(UpdateMode::Automatic)?;
            self.update_resources(UpdateMode::Automatic)?;
        }

        let Evaluated {
            sessions,
            close_game,
            accounts,
            warnings,
        } = file
            .evaluate(
                &selected.profile.task_context(),
                Timestamp::now(),
                &answers,
                &mut self.resolver(),
                |client, now| Ok(activity::is_side_story_open(client.into(), now)?),
            )
            .with_context(context)?;
        for warning in warnings {
            warn!("{}: {warning}", path.display());
        }

        let plan = RunPlan {
            start_env: selected.profile.start_env(),
            sessions,
            finish: selected.profile.finish(close_game),
        };
        if args.dry_run {
            print!("{}", preview::Preview::new(&accounts, &plan));
            return Ok(());
        }
        if plan.sessions.is_empty() {
            info!("All tasks are skipped, nothing to do");
            return Ok(());
        }

        let spec = self.device_spec(selected)?;
        let daemon = self.daemon()?;
        let interrupted = follow::Interrupted::register()?;
        let run = RunId::random();
        daemon.submit(run, Target::Spec(spec.into()), plan.clone())?;
        self.follow(&daemon, run, &plan, &interrupted, args)
    }

    /// Run a preset command if the profile uses config v2, otherwise return its arguments.
    pub(crate) fn run_v2_preset<P: IntoTaskConfig>(
        &self,
        params: P,
        args: &CommonArgs,
    ) -> Result<Option<P>> {
        let Some(selected) = self.v2_profile(args)? else {
            return Ok(Some(params));
        };
        if !args.dry_run {
            self.hot_update(UpdateMode::Automatic)?;
            self.update_resources(UpdateMode::Automatic)?;
        }

        let context = selected.profile.task_context();
        let resources = self.v2_resources(selected.profile.uses_user_resource())?;
        let task = params.into_task_plan(self, &context, &resources)?;
        let starts_game = task.task_type == TaskType::StartUp;
        if context.account.is_some() && !starts_game && task.task_type != TaskType::CloseDown {
            warn!("The task uses the current account, not the one of the profile");
        }

        // Only for display, the task is executed on its own.
        let plan = RunPlan {
            start_env: false,
            sessions: vec![SessionPlan {
                name: None,
                setup: None,
                tasks: vec![task.clone()],
            }],
            finish: maa_daemon::Finish::KeepRunning,
        };
        if args.dry_run {
            print!("{}", preview::Preview::new(&[], &plan));
            return Ok(None);
        }

        let spec = self.device_spec(&selected)?;
        let daemon = self.daemon()?;
        let interrupted = follow::Interrupted::register()?;
        let device = daemon.open(spec, false)?;
        if starts_game {
            interrupted.call(&daemon, || daemon.start_env(device))?;
        }
        let run = RunId::random();
        daemon.run_task(run, device, task)?;
        self.follow(&daemon, run, &plan, &interrupted, args)?;
        Ok(None)
    }

    /// Stop the environment that the game runs in, which also ends the game.
    pub(crate) fn stop_runtime(&self, args: &CommonArgs) -> Result<()> {
        let selected = self
            .v2_profile(args)?
            .context("`--runtime` requires a profile of version 2")?;
        let spec = self.device_spec(&selected)?;
        let daemon = self.daemon()?;
        let interrupted = follow::Interrupted::register()?;
        let device = daemon.open(spec, false)?;
        interrupted.call(&daemon, || daemon.stop_env(device))
    }

    fn device_spec(&self, selected: &SelectedProfile) -> Result<DeviceSpec> {
        let core = self.core_files()?;
        let library = match &core.library {
            Some(dir) => dir.join(MAA_CORE_LIB),
            // Let the system search for it.
            None => MAA_CORE_LIB.into(),
        };
        // The worker keeps these versions on disk for as long as it runs. This process does the
        // same and has locked them before.
        let core_lock = core.snapshot.as_ref().map(|snapshot| snapshot.lock_path());
        let resource_lock = self
            .resource_snapshot()?
            .and_then(|snapshot| snapshot.lock_path());
        let installation = Installation {
            profile: selected.name.clone(),
            library,
            user_dir: self.dirs().state().ensure()?.to_path_buf(),
            resources: self.v2_resources(false)?,
            user_resource: self.user_resource(),
            locks: core_lock.into_iter().chain(resource_lock).collect(),
        };
        let spec = selected.profile.device_spec(&installation)?;
        for dir in &spec.core.resources {
            migrate_legacy_tasks_json(&dir.join("resource"), self.dirs().hot_update_resource())?;
        }
        Ok(spec)
    }

    /// The `resource` directories that are loaded for every client, in loading order.
    fn v2_resources(&self, user_resource: bool) -> Result<Vec<PathBuf>> {
        let mut resources: Vec<_> = self.core_files()?.resource.iter().cloned().collect();
        if let Some(snapshot) = self.resource_snapshot()? {
            resources.push(snapshot.resource_dir().to_owned());
        }
        let hot_update = self.dirs().hot_update_resource();
        // Missing until the first update.
        if hot_update.is_dir() {
            resources.push(hot_update.to_owned());
        }
        if user_resource {
            resources.push(self.user_resource());
        }
        Ok(resources)
    }

    fn user_resource(&self) -> PathBuf {
        self.dirs().config().join("resource")
    }

    fn daemon(&self) -> Result<Daemon> {
        let program = std::env::current_exe().context("Failed to find the maa program")?;
        let launcher = maa_daemon::Launcher::new(program, ["worker".into()]);
        let options = maa_daemon::Options {
            lock_dir: self.dirs().state().join("locks").ensure()?.to_path_buf(),
            idle_timeout: IDLE_TIMEOUT,
        };
        Ok(Daemon::new(launcher, self.http()?.clone(), options))
    }
}

fn parse_answers(answers: &[String]) -> Result<BTreeMap<String, String>> {
    answers
        .iter()
        .map(|answer| {
            let (id, value) = answer
                .split_once('=')
                .with_context(|| format!("Invalid answer `{answer}`, expected `id=answer`"))?;
            Ok((id.trim().to_owned(), value.to_owned()))
        })
        .collect()
}

/// The name of a task for the user.
fn task_name(task: &TaskPlan) -> &str {
    task.name
        .as_deref()
        .unwrap_or_else(|| task.task_type.to_str())
}
