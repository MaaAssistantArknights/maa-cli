//! Commands with a profile of config v2.
//!
//! This finds and reads the files, asks the questions and shows the progress. The rest is up to
//! `maa-config` and `maa-executor`.

mod follow;
mod messages;
mod preview;
mod summary;

use std::{
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, bail};
use jiff::Timestamp;
use log::warn;
use maa_config::{
    profile::{Installation, Overrides, Profile},
    task::{AccountTasks, EvaluateArgs, TaskFile, sessions},
};
use maa_daemon::{Daemon, RunInfo, Submission, WhenBusy};
use maa_executor::{
    AutoReconnect, DeviceSpec, Env, EnvPlan, Login, RunPlan, SessionPlan, StopEnv, TaskPlan,
    device_dir_by_name, mask,
};
use maa_question::Resolver;
use maa_snapshot::Snapshot;
use maa_types::{ClientType, TaskType};
use tokio::select;

use self::follow::Interrupt;
pub use self::{follow::ActiveRun, summary::Summary};
use super::{
    CommonArgs, Files, migrate_legacy_tasks_json,
    preset::{Preset, PresetContext},
};
use crate::{
    activity,
    config::{FromFile, find_config_file, is_v2, read_version},
    context::AppContext,
    daemon,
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
    pub async fn run_file(&self, path: &Path, answers: &[(String, String)]) -> Result<()> {
        let context = || format!("Failed to load task file {}", path.display());
        let file = TaskFile::from_file(path).with_context(context)?;
        // The conditions may depend on the current activities.
        self.update_resources().await?;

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
        let name = path.file_stem().unwrap_or_default().display();
        let name = format!("run {name}");
        self.run(name, &self.files()?, Some(&accounts), plan).await
    }

    /// Starts the game and logs in, after starting the environment if necessary.
    pub async fn start_game(&self) -> Result<()> {
        self.check_overlay(TaskType::StartUp)?;
        self.update_resources().await?;
        let account = self.profile.task_context().account.clone();
        let session = SessionPlan {
            name: account.as_deref().map(mask),
            login: Some(Login { account }),
            tasks: Vec::new(),
        };
        let plan = self.profile.run_plan(vec![session], true, false);
        self.run("startup", &self.files()?, None, plan).await
    }

    /// Closes the game, which is not running if the environment is not running either.
    pub async fn close_game(&self) -> Result<()> {
        self.check_overlay(TaskType::CloseDown)?;
        let plan = self.profile.run_plan(Vec::new(), false, true);
        // This does not depend on the latest resources, so it also works offline.
        self.run("closedown", &self.files()?, None, plan).await
    }

    /// Runs the task of a preset command in the game as it is.
    pub async fn run_preset<P: Preset>(&self, preset: P) -> Result<()> {
        self.check_overlay(P::KIND)?;
        self.update_resources().await?;
        let files = self.files()?;
        let cx = PresetContext {
            app: self.app,
            resources: &files.resources,
        };
        let mut params = preset.into_params(&cx).await?;
        self.profile.task_context().fill(P::KIND, &mut params);
        let session = SessionPlan {
            name: None,
            login: None,
            tasks: vec![TaskPlan {
                name: None,
                kind: P::KIND,
                params,
            }],
        };
        let plan = self.profile.run_plan(vec![session], false, false);
        self.run(P::KIND.to_str().to_lowercase(), &files, None, plan)
            .await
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

    /// Starts the environment of the device without the game.
    pub async fn start_device(&self) -> Result<()> {
        self.change_environment("device start", EnvPlan {
            start: true,
            stop: StopEnv::Never,
        })
        .await
    }

    /// Stops the environment of the device, which also ends the game.
    pub async fn stop_device(&self) -> Result<()> {
        self.change_environment("device stop", EnvPlan {
            start: false,
            stop: StopEnv::Always,
        })
        .await
    }

    async fn change_environment(&self, name: &str, environment: EnvPlan) -> Result<()> {
        if !self.profile.has_environment() {
            bail!("maa can only start or stop Waydroid or an AVD with `device.avd_name`");
        }
        let plan = RunPlan {
            environment,
            ..self.profile.run_plan(Vec::new(), false, false)
        };
        self.run(name, &self.files()?, None, plan).await
    }

    /// Executes a plan, or shows it with `--dry-run`.
    ///
    /// `name` is shown to other programs, so it must not contain an account. `accounts` are the
    /// tasks of a task file, which the plan does not contain if they are skipped.
    async fn run(
        &self,
        name: impl Into<String>,
        files: &Files,
        accounts: Option<&[AccountTasks]>,
        plan: RunPlan,
    ) -> Result<()> {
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
        if accounts.is_some() && plan.sessions.is_empty() {
            println!("All tasks are skipped");
            return Ok(());
        }

        let submission = Submission {
            name: name.into(),
            device: self.device_spec(files)?,
            plan,
            // All other commands depend on what the game shows right now.
            when_busy: if accounts.is_some() {
                WhenBusy::Queue
            } else {
                WhenBusy::Fail
            },
            detached: self.args.detach,
        };
        let interrupt = Interrupt::register()?;
        let run = select! {
            run = ActiveRun::submit(self.app, submission) => run?,
            () = interrupt.wait() => bail!("Interrupted by user!"),
        };
        if self.args.detach {
            let RunInfo { id, name, .. } = &**run.info();
            println!("Submitted run {id} ({name}), see its progress with `maa watch {id}`");
            return Ok(());
        }
        let info = run.follow(interrupt.wait()).await?;
        let dir = device_dir_by_name(self.app.dirs().state(), &info.device);
        if !self.args.no_summary && !info.status.sessions.is_empty() {
            print!("{}", Summary::new(&info.status, &dir));
        }
        follow::result(&info.status, &dir)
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
        let mut spec = self.profile.device_spec(Installation {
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
        // The daemon can have another `PATH`. PlayCover does not use adb.
        let adb = &mut spec.connection.adb_path;
        if !adb.is_empty() {
            *adb = find_program(adb).with_context(|| {
                format!(
                    "`{adb}` was not found, install it or set `device.adb_path` in the profile, \
                     which is `device.sdk_path` for an AVD"
                )
            })?;
        }
        if let Some(Env::Avd { emulator, .. }) = &mut spec.environment {
            *emulator = find_program(emulator).with_context(|| {
                format!("`{emulator}` was not found, install the Android Emulator or set `device.sdk_path`")
            })?;
        }
        Ok(spec)
    }

    async fn update_resources(&self) -> Result<()> {
        if self.args.dry_run {
            return Ok(());
        }
        installer::hot_update::update(self.app, true).await?;
        installer::resource::update(self.app, true).await
    }

    fn files(&self) -> Result<Files> {
        Files::find(self.app, self.profile.uses_user_resource())
    }
}

/// Resolves the device and keeps the installed files locked until submission.
fn device(app: &AppContext, profile: Option<String>) -> Result<(Files, DeviceSpec)> {
    let args = CommonArgs {
        profile,
        ..CommonArgs::default()
    };
    let runner = Runner::new(app, &args)?;
    let files = runner.files()?;
    let spec = runner.device_spec(&files)?;
    Ok((files, spec))
}

/// Saves a screenshot as PNG.
pub fn screencap(app: &AppContext, profile: Option<String>, file: &Path) -> Result<()> {
    let (_files, spec) = device(app, profile)?;
    let png = worker::block_on(async {
        if let Some(png) = daemon::execute(app, async |mut client| {
            client.screenshot(spec.clone()).await
        })
        .await?
        {
            return anyhow::Ok(png);
        }
        let local = Daemon::new(daemon::executor(app)?, Duration::ZERO);
        let result = local.screenshot(spec).await;
        local.shutdown().await;
        Ok(result?)
    })??;
    if file.as_os_str() == "-" {
        let mut stdout = io::stdout().lock();
        stdout.write_all(&png)?;
        stdout.flush()?;
    } else {
        maa_atomic_fs::write(file, png)
            .with_context(|| format!("Failed to save screenshot to {}", file.display()))?;
    }
    Ok(())
}

/// Clicks a pixel of the screenshot.
pub fn click(app: &AppContext, profile: Option<String>, x: i32, y: i32) -> Result<()> {
    let (_files, spec) = device(app, profile)?;
    worker::block_on(async {
        if let Some(()) = daemon::execute(app, async |mut client| {
            client.click(spec.clone(), x, y).await
        })
        .await?
        {
            return Ok(());
        }
        let local = Daemon::new(daemon::executor(app)?, Duration::ZERO);
        let result = local.click(spec, x, y).await;
        local.shutdown().await;
        Ok(result?)
    })?
}

/// Returns the absolute path of a program, which is searched for in `PATH` if it is only a name.
fn find_program(program: &str) -> Option<String> {
    let mut path = PathBuf::from(program);
    if cfg!(windows) && path.extension().is_none() {
        path.set_extension("exe");
    }
    if path.components().count() == 1 {
        let dirs = std::env::var_os("PATH")?;
        path = std::env::split_paths(&dirs)
            .map(|dir| dir.join(&path))
            .find(|path| path.is_file())?;
    }
    std::path::absolute(path)
        .ok()?
        .into_os_string()
        .into_string()
        .ok()
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn programs_have_absolute_paths() {
        // Cargo is always there during a test.
        let cargo = find_program("cargo").unwrap();
        assert!(Path::new(&cargo).is_absolute());
        assert_eq!(find_program(&cargo).unwrap(), cargo);
        assert_eq!(find_program("no-such-program"), None);
        let relative = Path::new("tools").join("adb");
        let path = find_program(relative.to_str().unwrap()).unwrap();
        assert!(Path::new(&path).is_absolute());
    }
}
