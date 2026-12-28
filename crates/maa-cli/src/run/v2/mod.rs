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
use maa_daemon::{Daemon, Submission, WhenBusy};
use maa_question::Resolver;
use maa_run_types::{
    AutoReconnect, AvdController, DeviceKind, DeviceSpec, EnvPlan, GenericController, LinuxControl,
    LinuxInput, Login, MaaFw, RunInfo, RunPlan, SessionPlan, StopEnv, TaskPlan, WaydroidController,
};
use maa_snapshot::Snapshot;
use maa_str_ext::ToUtf8String;
use maa_task_params::Task;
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

        let mut profile = Profile::from_file(&path)
            .with_context(|| format!("Failed to load profile {}", path.display()))?;
        profile.apply(Overrides {
            user_resource: args.user_resource,
            auto_reconnect: args.no_auto_reconnect.then_some(AutoReconnect::Never),
        });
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
        if file.start_game() || file.close_game() {
            self.require_game_control()?;
        }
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
        self.require_game_control()?;
        self.check_overlay(TaskType::StartUp)?;
        self.update_resources().await?;
        let account = self.profile.task_context().account.clone();
        let session = SessionPlan {
            name: account.clone(),
            login: Some(Login { account }),
            tasks: Vec::new(),
        };
        let plan = self.profile.run_plan(vec![session], true, false);
        self.run("startup", &self.files()?, None, plan).await
    }

    /// Closes the game, which is not running if the environment is not running either.
    pub async fn close_game(&self) -> Result<()> {
        self.require_game_control()?;
        self.check_overlay(TaskType::CloseDown)?;
        let plan = self.profile.run_plan(Vec::new(), false, true);
        // This does not depend on the latest resources, so it also works offline.
        self.run("closedown", &self.files()?, None, plan).await
    }

    /// Runs the task of a preset command in the game as it is.
    pub async fn run_preset<P: Preset>(&self, preset: P) -> Result<()> {
        let kind = P::Params::KIND;
        self.check_overlay(kind)?;
        self.update_resources().await?;
        let files = self.files()?;
        let cx = PresetContext {
            app: self.app,
            resources: &files.resources,
        };
        let mut params = preset.into_params(&cx).await?.into();
        self.profile.task_context().fill(&mut params);
        let session = SessionPlan {
            name: None,
            login: None,
            tasks: vec![TaskPlan { name: None, params }],
        };
        let plan = self.profile.run_plan(vec![session], false, false);
        self.run(kind.to_str().to_lowercase(), &files, None, plan)
            .await
    }

    fn require_game_control(&self) -> Result<()> {
        if !self.profile.can_manage_game() {
            bail!(
                "Generic with the Linux control unit requires manual game control. Set `start_game` and `close_game` to false in the task file"
            );
        }
        Ok(())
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
            bail!(
                "maa can only start or stop MuMu, LDPlayer, Waydroid or an AVD with `device.avd_name`"
            );
        }
        let plan = RunPlan {
            environment,
            ..self.profile.run_plan(Vec::new(), false, false)
        };
        self.run(name, &self.files()?, None, plan).await
    }

    /// Executes a plan, or shows it with `--dry-run`.
    ///
    /// The preview uses `accounts` to include tasks skipped during evaluation.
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
            device: self.device_spec(files).await?,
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
        let status = &run.follow(interrupt.wait()).await?.status;
        if !self.args.no_summary && !status.sessions.is_empty() {
            print!("{}", Summary::new(status));
        }
        follow::result(status)
    }

    /// Returns the device to use, which refers to `files`.
    async fn device_spec(&self, files: &Files) -> Result<DeviceSpec> {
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
        // Resolve paths in the submitting process, which can have a different environment
        // from the daemon.
        match &mut spec.device {
            DeviceKind::Generic { controller } => match controller {
                GenericController::Adb(adb) => {
                    resolve_adb(&mut adb.adb.adb_path, "device.controller.adb_path")?;
                }
                GenericController::MaaFw(MaaFw::Linux { control, .. }) => {
                    if control.uses_wlr() && control.wayland_display.is_none() {
                        control.wayland_display = Some(std::env::var("WAYLAND_DISPLAY").context(
                            "set device.controller.wayland_display or WAYLAND_DISPLAY to use Wlr",
                        )?);
                    }
                    resolve_linux(control)?;
                }
                GenericController::MaaFw(MaaFw::AndroidNative(native)) => {
                    resolve_path(&mut native.library_path)?;
                }
            },
            DeviceKind::Avd {
                adb,
                launch,
                controller,
            } => {
                resolve_adb(&mut adb.adb_path, "device.sdk_path")?;
                if let Some(launch) = launch {
                    launch.emulator = find_program(&launch.emulator).with_context(|| {
                        format!("`{}` was not found, install the Android Emulator or set `device.sdk_path`", launch.emulator)
                    })?;
                }
                if let AvdController::ModAvd { root } = controller
                    && root.is_none()
                {
                    *root = installer::modavd::extras(self.app).await;
                }
            }
            DeviceKind::MuMu { instance, .. } | DeviceKind::LdPlayer { instance, .. } => {
                resolve_adb(&mut instance.adb_path, "device.path")?;
            }
            DeviceKind::Waydroid {
                adb_path,
                controller,
            } => {
                resolve_adb(adb_path, "device.adb_path")?;
                if let WaydroidController::MaaFw {
                    control,
                    runtime_dir,
                } = controller
                {
                    *runtime_dir = resolve_linux(control)?;
                }
            }
            DeviceKind::PlayCover(_) => {}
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
async fn device(app: &AppContext, profile: Option<String>) -> Result<(Files, DeviceSpec)> {
    let args = CommonArgs {
        profile,
        ..CommonArgs::default()
    };
    let runner = Runner::new(app, &args)?;
    let files = runner.files()?;
    let spec = runner.device_spec(&files).await?;
    Ok((files, spec))
}

/// Saves a screenshot as PNG.
pub fn screencap(app: &AppContext, profile: Option<String>, file: &Path) -> Result<()> {
    let png = worker::block_on(async {
        let (_files, spec) = device(app, profile).await?;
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
    worker::block_on(async {
        let (_files, spec) = device(app, profile).await?;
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

fn resolve_adb(adb: &mut String, setting: &str) -> Result<()> {
    *adb = find_program(adb).with_context(|| {
        format!("`{adb}` was not found, install it or set `{setting}` in the profile")
    })?;
    Ok(())
}

fn resolve_path(path: &mut String) -> Result<()> {
    if path.is_empty() {
        bail!("the controller path cannot be empty");
    }
    *path = std::path::absolute(maa_dirs::expand_tilde(Path::new(path)))?.to_utf8_string()?;
    Ok(())
}

/// Only Waydroid can report its display after submission, so return the caller's runtime directory.
fn resolve_linux(control: &mut LinuxControl) -> Result<Option<PathBuf>> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute());
    let socket = |name: &mut String| -> Result<()> {
        if name.is_empty() {
            bail!("the controller socket name cannot be empty");
        }
        let path = maa_dirs::expand_tilde(Path::new(name));
        if path.is_absolute() {
            *name = path.to_utf8_string()?;
        } else {
            let dir = dir
                .as_ref()
                .context("set XDG_RUNTIME_DIR or use an absolute controller socket path")?;
            *name = dir.join(path).to_utf8_string()?;
        }
        Ok(())
    };
    if let Some(display) = &mut control.wayland_display {
        socket(display)?;
    }
    match &mut control.input {
        LinuxInput::Wlr {} => {}
        LinuxInput::UInput { device_path, .. } => resolve_path(device_path)?,
        LinuxInput::Libei { socket_path } => socket(socket_path)?,
    }
    Ok(dir)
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
