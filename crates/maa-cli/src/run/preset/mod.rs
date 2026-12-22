use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use maa_config::PROFILE_PARAMS;
use maa_daemon::TaskPlan;
use maa_json_ext::{MapOps, Value, insert, object};
use maa_types::TaskType;

use crate::config::{
    find_config_file, load_overlay,
    task::{ClientType, Task, TaskConfig},
};

fn default_file(dirs: &maa_dirs::Dirs, task_type: TaskType) -> std::path::PathBuf {
    maa_dirs::join!(dirs.config(), "overlays", task_type.to_str().to_lowercase())
}

trait ToTaskType {
    fn to_task_type(&self) -> TaskType;
}

struct TaskContext<'c> {
    app: &'c crate::App,
    default: Value,
    /// `None` if the profile uses config v1.
    resources: Option<&'c [PathBuf]>,
}

impl TaskContext<'_> {
    fn base_dirs(&self) -> Result<&[PathBuf]> {
        match self.resources {
            Some(resources) => Ok(resources),
            None => Ok(self.app.profile()?.resources.base_dirs()),
        }
    }
}

trait IntoParameters {
    fn into_parameters(self, context: TaskContext<'_>) -> Result<Value>;
}

trait IntoOverrides {
    fn into_overrides(self) -> Result<Value>;
}

impl<T: IntoOverrides> IntoParameters for T {
    fn into_parameters(self, mut context: TaskContext<'_>) -> Result<Value> {
        context.default.merge(self.into_overrides()?);
        Ok(context.default)
    }
}

pub trait IntoTaskConfig {
    fn into_task_config(self, app: &crate::App) -> Result<TaskConfig>;

    /// The same task for a profile of config v2, which provides some of the parameters.
    fn into_task_plan(
        self,
        app: &crate::App,
        profile: &maa_config::TaskContext,
        resources: &[PathBuf],
    ) -> Result<TaskPlan>;
}

impl<T> IntoTaskConfig for T
where
    T: ToTaskType + IntoParameters,
{
    fn into_task_config(self, app: &crate::App) -> Result<TaskConfig> {
        let task_type = self.to_task_type();
        let default = load_overlay(default_file(app.dirs(), task_type))
            .context("Failed to load default task config")?;
        let context = TaskContext {
            app,
            default,
            resources: None,
        };
        let params = self.into_parameters(context)?;
        let task = Task::new(task_type, params);
        TaskConfig::new_with_task(task)
    }

    fn into_task_plan(
        self,
        app: &crate::App,
        profile: &maa_config::TaskContext,
        resources: &[PathBuf],
    ) -> Result<TaskPlan> {
        let task_type = self.to_task_type();
        if let Some(overlay) = find_config_file(default_file(app.dirs(), task_type)) {
            // Ignoring it silently could lift a limit, for example on the use of potions.
            bail!(
                "{} has no effect with a profile of version 2, please remove it",
                overlay.display()
            );
        }

        let context = TaskContext {
            app,
            default: object!(),
            resources: Some(resources),
        };
        let Value::Object(mut params) = self.into_parameters(context)? else {
            bail!("The parameters of a task must be an object");
        };
        if let Some(name) = PROFILE_PARAMS
            .iter()
            .find(|name| params.contains_key(**name))
        {
            bail!("`{name}` is set by the profile, please remove the option");
        }
        if task_type == TaskType::StartUp {
            params.insert("start_game_enabled".to_owned(), true.into());
        }
        profile.fill(task_type, &mut params);
        Ok(TaskPlan {
            name: None,
            task_type,
            params,
        })
    }
}

#[derive(clap::Args)]
pub(crate) struct StartUpParams {
    client_type: Option<ClientType>,
    #[arg(long, alias = "account")]
    account_name: Option<String>,
}

impl ToTaskType for StartUpParams {
    fn to_task_type(&self) -> TaskType {
        TaskType::StartUp
    }
}

impl IntoOverrides for StartUpParams {
    fn into_overrides(self) -> Result<Value> {
        let mut value = object!();

        if let Some(client_type) = self.client_type {
            insert!(value, "start_game_enabled" => true, "client_type" => client_type.to_str());
        }

        insert!(value, "account_name" => @if_some self.account_name);

        Ok(value)
    }
}

#[derive(clap::Args)]
pub(crate) struct CloseDownParams {
    /// Client type, default to Official
    client: Option<ClientType>,
}

impl ToTaskType for CloseDownParams {
    fn to_task_type(&self) -> TaskType {
        TaskType::CloseDown
    }
}

impl IntoParameters for CloseDownParams {
    fn into_parameters(self, mut context: TaskContext<'_>) -> Result<Value> {
        // The profile provides the client type with config v2.
        let client = self
            .client
            .or_else(|| context.resources.is_none().then(ClientType::default));
        insert!(context.default, "client_type" => @if_some client.map(ClientType::to_str));
        Ok(context.default)
    }
}

mod fight;
pub use fight::FightParams;

mod copilot;
pub use copilot::{CopilotParams, ParadoxCopilotParams, SSSCopilotParams};

mod roguelike;
pub use roguelike::RoguelikeParams;

mod reclamation;
pub use reclamation::ReclamationParams;

#[cfg(test)]
fn test_context() -> TaskContext<'static> {
    use std::sync::LazyLock;

    static APP: LazyLock<crate::App> = LazyLock::new(crate::App::for_test);

    TaskContext {
        app: &APP,
        default: object!(),
        resources: None,
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_dirs::Ensure;

    use super::*;
    use crate::command::{Command, parse_from};

    #[test]
    fn omitted_arguments_keep_overlay_values() -> Result<()> {
        let mut context = test_context();
        context.default = object!("times" => 5, "medicine" => 3, "drops" => object!("30012" => 1));
        let Command::Fight { params, .. } =
            parse_from(["maa", "fight", "1-7", "--medicine", "0", "-D30011=2"]).command
        else {
            unreachable!("parsed a fight command");
        };
        let params = params.into_parameters(context)?;
        assert_eq!(params["times"], 5);
        assert_eq!(params["medicine"], 0);
        assert_eq!(params["drops"], object!("30012" => 1, "30011" => 2));
        Ok(())
    }

    #[test]
    fn into_task_config() -> Result<()> {
        struct TestParams {
            bar: Option<i32>,
        }

        impl ToTaskType for TestParams {
            fn to_task_type(&self) -> TaskType {
                TaskType::Custom
            }
        }

        impl IntoOverrides for TestParams {
            fn into_overrides(self) -> Result<Value> {
                let mut value = object!();
                if let Some(bar) = self.bar {
                    insert!(value, "bar" => bar);
                }
                Ok(value)
            }
        }

        let tmp = tempfile::tempdir()?;
        let app = crate::App::for_test_at(tmp.path());
        let default = default_file(app.dirs(), TaskType::Custom).with_extension("toml");

        // Test without overlay file and without CLI args
        let task_config = TestParams { bar: None }
            .into_task_config(&app)
            .unwrap()
            .tasks;
        assert_eq!(task_config.len(), 1);
        assert_eq!(task_config[0].task_type, TaskType::Custom);
        assert_eq!(task_config[0].params, object!());

        // Create overlay file with foo = 42
        default.parent().unwrap().ensure().unwrap();
        let mut file = std::fs::File::create(&default).unwrap();
        use std::io::Write;
        writeln!(file, "foo = 42").unwrap();
        drop(file);

        // Test with overlay file but without CLI args - should use overlay values
        let task_config = TestParams { bar: None }
            .into_task_config(&app)
            .unwrap()
            .tasks;
        assert_eq!(task_config.len(), 1);
        assert_eq!(task_config[0].task_type, TaskType::Custom);
        assert_eq!(task_config[0].params, object!("foo" => 42));

        // Test with overlay file and CLI args - CLI should override overlay
        let mut file = std::fs::File::create(&default).unwrap();
        writeln!(file, "foo = 42").unwrap();
        writeln!(file, "bar = 100").unwrap();
        drop(file);

        let task_config = TestParams { bar: Some(200) }
            .into_task_config(&app)
            .unwrap()
            .tasks;
        assert_eq!(task_config.len(), 1);
        assert_eq!(task_config[0].task_type, TaskType::Custom);
        // CLI arg "bar = 200" should override overlay "bar = 100"
        // Overlay "foo = 42" should be preserved
        assert_eq!(task_config[0].params, object!("foo" => 42, "bar" => 200));

        Ok(())
    }

    #[test]
    fn parse_startup_params() {
        fn parse<I, T>(args: I) -> Value
        where
            I: IntoIterator<Item = T>,
            T: Into<std::ffi::OsString> + Clone,
        {
            let command = parse_from(args).command;
            match command {
                Command::StartUp { params, .. } => {
                    assert_eq!(params.to_task_type(), TaskType::StartUp);
                    params.into_parameters(test_context()).unwrap()
                }
                _ => panic!("Not a StartUp command"),
            }
        }

        assert_eq!(parse(["maa", "startup"]), object!());

        assert_eq!(
            parse(["maa", "startup", "Official"]),
            object!(
                "client_type" => "Official",
                "start_game_enabled" => true
            )
        );

        assert_eq!(
            parse(["maa", "startup", "YoStarEN", "--account", "account"]),
            object!(
                "client_type" => "YoStarEN",
                "start_game_enabled" => true,
                "account_name" => "account"
            )
        );
    }

    #[test]
    fn parse_closedown_params() {
        fn parse<I, T>(args: I) -> Value
        where
            I: IntoIterator<Item = T>,
            T: Into<std::ffi::OsString> + Clone,
        {
            let cmd = parse_from(args).command;
            match cmd {
                Command::CloseDown { params, .. } => {
                    assert_eq!(params.to_task_type(), TaskType::CloseDown);
                    params.into_parameters(test_context()).unwrap()
                }
                _ => panic!("Not a CloseDown command"),
            }
        }

        assert_eq!(
            parse(["maa", "closedown"]),
            object!("client_type" => "Official")
        );

        assert_eq!(
            parse(["maa", "closedown", "YoStarEN"]),
            object!("client_type" => "YoStarEN")
        );
    }
}
