use anyhow::{Context, Result};
use maa_json_ext::{Map, MapOps, Value, insert, object};
use maa_types::TaskType;

use super::RunContext;
use crate::config::{
    FindFileOrDefault,
    task::{ClientType, Task, TaskConfig},
};

fn default_file(dirs: &maa_dirs::Dirs, task_type: TaskType) -> std::path::PathBuf {
    maa_dirs::join!(dirs.config(), "overlays", task_type.to_str().to_lowercase())
}

trait ToTaskType {
    fn to_task_type(&self) -> TaskType;
}

struct TaskContext<'c> {
    run: &'c RunContext<'c>,
    default: Value,
}

trait IntoParameters {
    fn into_parameters(self, context: TaskContext<'_>) -> Result<Value>;
}

/// Command line arguments that are converted to parameters without a [`TaskContext`].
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
    fn into_task_config(self, cx: &RunContext) -> Result<TaskConfig>;
}

impl<T> IntoTaskConfig for T
where
    T: ToTaskType + IntoParameters,
{
    fn into_task_config(self, cx: &RunContext) -> Result<TaskConfig> {
        let task_type = self.to_task_type();
        let default = Map::find_file_or_default(default_file(cx.app.dirs(), task_type))
            .context("Failed to load default task config")?;
        let context = TaskContext {
            run: cx,
            default: default.into(),
        };
        let params = self.into_parameters(context)?;
        let task = Task::new(task_type, params);
        TaskConfig::new_with_task(task)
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
    #[arg(default_value = "Official")]
    client: ClientType,
}

impl ToTaskType for CloseDownParams {
    fn to_task_type(&self) -> TaskType {
        TaskType::CloseDown
    }
}

impl IntoOverrides for CloseDownParams {
    fn into_overrides(self) -> Result<Value> {
        Ok(object! { "client_type" => self.client.to_str() })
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
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_dirs::Ensure;

    use super::*;
    use crate::{
        command::{Command, parse_from},
        config::asst::AsstConfig,
        context::AppContext,
    };

    #[test]
    fn omitted_arguments_keep_overlay_values() -> Result<()> {
        let Command::Fight { params, .. } =
            parse_from(["maa", "fight", "1-7", "--medicine", "0", "-D30011=2"]).command
        else {
            unreachable!("parsed a fight command");
        };
        let mut value = object!("times" => 5, "medicine" => 3, "drops" => object!("30012" => 1));
        value.merge(params.into_overrides()?);
        assert_eq!(value["times"], 5);
        assert_eq!(value["medicine"], 0);
        assert_eq!(value["drops"], object!("30012" => 1, "30011" => 2));
        Ok(())
    }

    #[test]
    fn into_task_config() {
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

        let tmp = tempfile::tempdir().unwrap();
        let app = AppContext::for_test_at(tmp.path());
        let profile = AsstConfig::default().resolve(&app).unwrap();
        let cx = RunContext { app: &app, profile };
        let default = default_file(app.dirs(), TaskType::Custom).with_extension("toml");

        // Test without overlay file and without CLI args
        let task_config = TestParams { bar: None }
            .into_task_config(&cx)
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
            .into_task_config(&cx)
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
            .into_task_config(&cx)
            .unwrap()
            .tasks;
        assert_eq!(task_config.len(), 1);
        assert_eq!(task_config[0].task_type, TaskType::Custom);
        // CLI arg "bar = 200" should override overlay "bar = 100"
        // Overlay "foo = 42" should be preserved
        assert_eq!(task_config[0].params, object!("foo" => 42, "bar" => 200));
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
                    params.into_overrides().unwrap()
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
                    params.into_overrides().unwrap()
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
