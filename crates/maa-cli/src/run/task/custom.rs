use std::path::Path;

use anyhow::{Context, Result};
use clap::Args;
use clap_complete::ArgValueCompleter;
use maa_dirs as dirs;
use maa_value::prelude::MapOps;

use super::{IntoTaskConfig, load_overlay};
use crate::{
    config::{
        FindFile,
        asst::AsstConfig,
        task::{TaskConfig, TaskConfigTemplate},
    },
    tasks::Tasks,
};

#[derive(Args)]
pub(crate) struct RunParams {
    /// Name of the task to run
    ///
    /// The task name is the name of the task file without the extension.
    /// The task file must be in the `tasks` directory of the config directory.
    /// The task file must be in the TOML, YAML or JSON format.
    #[arg(add = ArgValueCompleter::new(Tasks::completer))]
    task: String,
}

impl IntoTaskConfig for RunParams {
    fn into_task_config(self, _: &AsstConfig) -> Result<TaskConfig> {
        self.load(dirs::config())
    }
}

impl RunParams {
    fn load(self, config_dir: &Path) -> Result<TaskConfig> {
        let path = config_dir.join("tasks").join(self.task);
        let mut config = TaskConfigTemplate::find_file(path)
            .context("Failed to find task file!")?
            .init()
            .context("Failed to initialize task config!")?;

        for task in &mut config.tasks {
            task.params
                .merge_defaults(load_overlay(config_dir, task.task_type)?);
        }

        config.finish()
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_str_ext::ToUtf8String;

    use super::*;
    use crate::{
        command::{Command, parse_from},
        run::CommonArgs,
    };

    #[test]
    fn parse_run_params() {
        let parse = |args: &[&str]| {
            let Command::Run { params, common } = parse_from(args).command else {
                panic!("expected run command");
            };
            assert_eq!(params.task, "task");
            common
        };

        assert_eq!(parse(&["maa", "run", "task"]), CommonArgs::default());
        for flag in ["-a", "--addr"] {
            let common = parse(&["maa", "run", "task", flag, "addr"]);
            assert_eq!(common.addr.as_deref(), Some("addr"));
        }
        assert!(parse(&["maa", "run", "task", "--user-resource"]).user_resource);
    }

    #[test]
    fn overlays_apply_after_init() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        std::fs::create_dir(root.join("tasks"))?;
        std::fs::create_dir(root.join("overlays"))?;
        std::fs::write(
            root.join("tasks/daily.toml"),
            r#"
            startup = true
            [[tasks]]
            type = "Fight"
            [tasks.params]
            enable = false
            medicine = { deps = { times = 2 }, default = 3 }
        "#,
        )?;
        std::fs::write(
            root.join("overlays/fight.toml"),
            "times = 2\nmedicine = 1\nenable = true",
        )?;
        std::fs::write(
            root.join("overlays/startup.toml"),
            "client_type = 'YoStarJP'",
        )?;

        let config = RunParams {
            task: "daily".into(),
        }
        .load(root)?;
        assert_eq!(
            config.client_type,
            crate::config::task::ClientType::YoStarJP
        );
        let params = &config.tasks[1].params;
        assert_eq!(params.get_typed("enable"), Some(false));
        assert_eq!(params.get_typed("times"), Some(2));
        assert_eq!(params.get_typed("medicine"), Some(1));
        Ok(())
    }

    #[test]
    fn loads_absolute_task_file() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("example.toml");
        std::fs::write(&path, "client_type = 'YoStarJP'\ntasks = []")?;
        let params = RunParams {
            task: path.to_utf8_string()?,
        };
        let config = params.into_task_config(&AsstConfig::default())?;
        assert_eq!(
            config.client_type,
            crate::config::task::ClientType::YoStarJP
        );
        Ok(())
    }
}
