use anyhow::{Context, Result};
use clap::Args;
use clap_complete::ArgValueCompleter;
use maa_dirs as dirs;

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
        let path = dirs::abs_config(&self.task, Some("tasks")).unwrap_or_else(|| self.task.into());
        TaskConfigTemplate::find_file(path)
            .context("Failed to find task file!")?
            .init(load_overlay)
            .context("Failed to initialize task config!")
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
