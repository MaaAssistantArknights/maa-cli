mod client_type;
pub use client_type::ClientType;

mod condition;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use condition::Condition;
pub use condition::{TimeOffset, remainder_of_day_mod};
use maa_types::TaskType;
use maa_value::prelude::*;
use serde::Deserialize;

use super::FindFileOrDefault;
use crate::dirs;

pub(crate) fn load_overlay(config_dir: &Path, task_type: TaskType) -> Result<MAAValue> {
    let path = config_dir
        .join("overlays")
        .join(task_type.to_str().to_lowercase());
    MAAValue::find_file_or_default(&path)
        .with_context(|| format!("Failed to load task overlay {}", path.display()))
}

#[cfg_attr(test, derive(PartialEq, Debug))]
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct TaskVariant {
    #[serde(default)]
    condition: Condition,
    #[serde(default)]
    params: MAAValueTemplate,
}

impl TaskVariant {
    pub fn is_active(&self) -> bool {
        self.condition.is_active()
    }
}

#[cfg_attr(test, derive(PartialEq))]
#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "kebab-case")]
/// How to select params from different variants
///
/// If the strategy is `First`, the params from the first active variant will be used.
/// If the strategy is `Merge`, the params from all active variants will be merged,
/// and the params from the later variants will override the params from the earlier variants.
/// The default strategy is `First`.
pub enum Strategy {
    #[default]
    First,
    Merge,
}

#[cfg_attr(test, derive(PartialEq, Debug))]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskTemplate {
    #[serde(default)]
    name: Option<String>,
    #[serde(rename = "type")]
    task_type: TaskType,
    #[serde(default)]
    params: MAAValueTemplate,
    #[serde(default)]
    strategy: Strategy,
    #[serde(default)]
    variants: Vec<TaskVariant>,
}

impl TaskTemplate {
    fn new(task_type: TaskType, params: MAAValueTemplate) -> Self {
        Self {
            name: None,
            task_type,
            strategy: Strategy::default(),
            params,
            variants: Vec::new(),
        }
    }

    fn select_variants(&mut self) -> bool {
        if self.variants.is_empty() {
            return true;
        }
        let mut selected = false;
        for variant in self.variants.drain(..) {
            if variant.is_active() {
                self.params.merge(variant.params);
                selected = true;
                if matches!(self.strategy, Strategy::First) {
                    break;
                }
            }
        }
        selected
    }

    pub fn task_type(&self) -> TaskType {
        self.task_type
    }
}

#[cfg(test)]
impl TaskTemplate {
    pub fn with_name(mut self, name: String) -> Self {
        self.name = Some(name);
        self
    }

    pub fn with_strategy(mut self, strategy: Strategy) -> Self {
        self.strategy = strategy;
        self
    }

    pub fn with_variants(mut self, variants: Vec<TaskVariant>) -> Self {
        self.variants = variants;
        self
    }

    pub fn push_variant(&mut self, variants: TaskVariant) -> &mut Self {
        self.variants.push(variants);
        self
    }
}

#[derive(Deserialize)]
pub struct TaskConfigTemplate {
    client_type: Option<ClientType>,
    startup: Option<bool>,
    closedown: Option<bool>,
    tasks: Vec<TaskTemplate>,
}

impl TaskConfigTemplate {
    pub fn init(mut self, config_dir: &Path) -> Result<TaskConfig> {
        let mut startup = self.startup;
        let mut closedown = self.closedown;
        let mut client_type = self.client_type;
        let mut overlay_client = None;

        let mut tasks: Vec<Task> = Vec::new();

        use TaskType::*;

        self.tasks.retain_mut(TaskTemplate::select_variants);
        if startup == Some(true) && !self.tasks.iter().any(|task| task.task_type == StartUp) {
            self.tasks.insert(
                0,
                TaskTemplate::new(StartUp, template!("start_game_enabled" => true)),
            );
        }
        if closedown == Some(true) && !self.tasks.iter().any(|task| task.task_type == CloseDown) {
            self.tasks.push(TaskTemplate::new(CloseDown, template!()));
        }

        for task in self.tasks {
            let task_type = task.task_type();
            let forced = (task_type == StartUp && startup == Some(true))
                || (task_type == CloseDown && closedown == Some(true));
            let mut params = task.params.resolve()?;
            let explicit_client = params.get("client_type").is_some();
            if forced || params.get_or("enable", true) {
                let mut overlay = load_overlay(config_dir, task_type)?;
                overlay.merge(params);
                params = overlay;
            }

            match task_type {
                StartUp => {
                    if determine_start_app(&params) {
                        startup.get_or_insert(true);
                    } else if forced {
                        insert!(params, "enable" => true, "start_game_enabled" => true);
                    }
                }
                CloseDown => {
                    if determine_close_app(&params) {
                        closedown.get_or_insert(true);
                    } else if forced {
                        insert!(params, "enable" => true);
                    }
                }
                _ => {}
            }

            normalize_task_params(task_type, &mut params)?;

            if (explicit_client || params.get_or("enable", true))
                && let Some(s) = params.get_typed::<&str>("client_type")
            {
                let client = s.parse()?;
                match (explicit_client, client_type) {
                    (false, _) => {
                        overlay_client.get_or_insert(client);
                    }
                    (true, None) => client_type = Some(client),
                    (true, Some(previous)) if previous != client => log::warn!(
                        "Task {} has client_type {client}, but the client type is set to {previous} in previous tasks or config",
                        task.name.as_deref().unwrap_or_else(|| task_type.to_str()),
                    ),
                    _ => {}
                }
            }

            let mut inited_task = Task::new(task_type, params);

            if let Some(name) = task.name {
                inited_task = inited_task.with_name(name);
            }

            tasks.push(inited_task)
        }

        let client_type = client_type.or(overlay_client).unwrap_or_default();

        // If client type is set in any task, set client type in all tasks automatically
        for task in tasks.iter_mut() {
            let task_type = task.task_type;
            let params = &mut task.params;

            // Set client type in task automatically
            if matches!(task_type, StartUp | Fight | CloseDown) {
                insert!(*params, "client_type" => client_type.to_str());
            }
        }

        Ok(TaskConfig {
            client_type,
            start_app: startup.unwrap_or(false),
            close_app: closedown.unwrap_or(false),
            tasks,
        })
    }
}

#[cfg_attr(test, derive(PartialEq, Debug))]
pub struct TaskConfig {
    pub client_type: ClientType,
    pub start_app: bool,
    pub close_app: bool,
    pub tasks: Vec<Task>,
}

impl TaskConfig {
    pub fn new_with_task(task: Task) -> Result<Self> {
        let mut task = task;
        let client_type = task
            .params
            .get_typed::<&str>("client_type")
            .map(|v| v.parse())
            .transpose()?
            .unwrap_or(ClientType::Official);
        normalize_task_params(task.task_type, &mut task.params)?;

        match task.task_type {
            TaskType::StartUp => Ok(Self {
                client_type,
                start_app: determine_start_app(&task.params),
                close_app: false,
                tasks: vec![task],
            }),
            TaskType::CloseDown => Ok(Self {
                client_type,
                start_app: false,
                close_app: determine_close_app(&task.params),
                tasks: vec![task],
            }),
            _ => Ok(Self {
                client_type,
                start_app: false,
                close_app: false,
                tasks: vec![task],
            }),
        }
    }
}

fn determine_start_app(params: &MAAValue) -> bool {
    params.get_or("enable", true) && params.get_or("start_game_enabled", false)
}

fn determine_close_app(params: &MAAValue) -> bool {
    params.get_or("enable", true)
}

fn normalize_task_params(task_type: TaskType, params: &mut MAAValue) -> Result<()> {
    // For any task that has a filename parameter and the filename parameter is
    // not an absolute path, treat it as relative to the config directory.
    if let Some(value) = params.get_mut("filename") {
        let file = PathBuf::from(value.as_str().context("filename must be a string")?);
        let sub_dir = task_type.to_str().to_lowercase();
        if let Some(path) = dirs::abs_config(file, Some(sub_dir)) {
            *value = path.try_into()?;
        }
    }

    Ok(())
}

#[cfg_attr(test, derive(PartialEq, Debug))]
pub struct Task {
    pub name: Option<String>,
    pub task_type: TaskType,
    pub params: MAAValue,
}

impl Task {
    pub const fn new(task_type: TaskType, params: MAAValue) -> Self {
        Self {
            name: None,
            task_type,
            params,
        }
    }

    fn with_name(mut self, name: String) -> Self {
        self.name = Some(name);
        self
    }

    pub fn name_or_default(&self) -> &str {
        self.name
            .as_deref()
            .unwrap_or_else(|| self.task_type.to_str())
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    mod task {
        use super::*;

        #[test]
        fn is_active() {
            fn test_with_veriants(variants: Vec<TaskVariant>, expected: bool) {
                assert_eq!(
                    TaskTemplate::new(TaskType::StartUp, template!())
                        .with_variants(variants)
                        .select_variants(),
                    expected
                );
            }

            fn always_active() -> TaskVariant {
                TaskVariant {
                    condition: Condition::Always,
                    params: MAAValueTemplate::default(),
                }
            }

            fn never_active() -> TaskVariant {
                TaskVariant {
                    condition: Condition::Not {
                        condition: Box::new(Condition::Always),
                    },
                    params: MAAValueTemplate::default(),
                }
            }

            test_with_veriants(vec![always_active()], true);
            test_with_veriants(vec![never_active()], false);
            test_with_veriants(vec![always_active(), never_active()], true);
            test_with_veriants(vec![never_active(), always_active()], true);
            test_with_veriants(vec![never_active(), never_active()], false);
        }

        #[test]
        fn get_type() {
            assert_eq!(
                TaskTemplate::new(TaskType::StartUp, template!()).task_type(),
                TaskType::StartUp,
            );
        }

        #[test]
        fn get_params() {
            fn test_with_variants(
                base: MAAValueTemplate,
                strategy: Strategy,
                variants: impl IntoIterator<Item = MAAValueTemplate>,
                expected: MAAValueTemplate,
            ) {
                let mut task = TaskTemplate::new(TaskType::StartUp, base).with_strategy(strategy);
                for v in variants {
                    task.push_variant(TaskVariant {
                        condition: Condition::Always,
                        params: v,
                    });
                }

                assert!(task.select_variants());
                assert_eq!(task.params, expected);
            }

            test_with_variants(
                template!("a" => 1),
                Strategy::First,
                vec![],
                template!("a" => 1),
            );

            test_with_variants(
                template!("a" => 1),
                Strategy::First,
                vec![template!()],
                template!("a" => 1),
            );

            test_with_variants(
                template!(),
                Strategy::First,
                vec![template!("a" => 1)],
                template!("a" => 1),
            );

            test_with_variants(
                template!("a" => 1),
                Strategy::First,
                vec![template!("b" => 2)],
                template!("a" => 1, "b" => 2),
            );

            test_with_variants(
                template!("a" => 1),
                Strategy::First,
                vec![template!("a" => 2)],
                template!("a" => 2),
            );

            test_with_variants(
                template!("a" => 1),
                Strategy::First,
                vec![template!("a" => 2), template!("a" => 3)],
                template!("a" => 2),
            );

            test_with_variants(
                template!("a" => 1),
                Strategy::Merge,
                vec![template!("a" => 2), template!("a" => 3)],
                template!("a" => 3),
            );

            test_with_variants(
                template!("a" => 1),
                Strategy::First,
                vec![template!("a" => 2), template!("b" => 4)],
                template!("a" => 2),
            );

            test_with_variants(
                template!("a" => 1),
                Strategy::Merge,
                vec![template!("a" => 2), template!("b" => 4)],
                template!("a" => 2, "b" => 4),
            );

            assert_eq!(
                {
                    let mut task =
                        TaskTemplate::new(TaskType::StartUp, template!("a" => 1, "c" => 5))
                            .with_strategy(Strategy::First);
                    task.push_variant(TaskVariant {
                        condition: Condition::Not {
                            condition: Box::new(Condition::Always),
                        },
                        params: template!("a" => 2),
                    });
                    task.push_variant(TaskVariant {
                        condition: Condition::Always,
                        params: template!("a" => 3, "b" => 4),
                    });
                    assert!(task.select_variants());
                    task.params
                },
                template!("a" => 3, "b" => 4, "c" => 5),
            );
        }
    }

    mod task_config {
        use TaskType::*;

        use super::*;

        #[test]
        fn overlay_fills_gaps_after_resolving_task_and_selected_variants() -> Result<()> {
            let root = tempfile::tempdir()?;
            let overlays = root.path().join("overlays");
            std::fs::create_dir(&overlays)?;
            std::fs::write(
                overlays.join("fight.toml"),
                r#"
                report_to_penguin = true
                report_to_yituliu = true
                yituliu_id = "inherited"
                stone = 5
                medicine = 4
                drops = { a = 1, b = 2, c = 3 }
                literal = { default = true }
                "#,
            )?;
            let config = toml::from_str::<TaskConfigTemplate>(
                r#"
                [[tasks]]
                type = "Fight"
                strategy = "merge"
                [tasks.params]
                report_to_penguin = false
                stone = 0
                medicine = 3
                drops = { b = 3, c = 4 }
                yituliu_id = { deps = { report_to_yituliu = true }, default = "local" }
                times = { deps = { medicine = 0 }, default = 2 }
                [[tasks.variants]]
                params = { medicine = 2, drops = { c = 5 } }
                [[tasks.variants]]
                params = { medicine = 0 }
            "#,
            )?
            .init(root.path())?;
            assert_eq!(
                config.tasks[0].params,
                object!(
                    "client_type" => "Official",
                    "report_to_penguin" => false,
                    "report_to_yituliu" => true,
                    "yituliu_id" => "inherited",
                    "times" => 2,
                    "stone" => 0,
                    "medicine" => 0,
                    "drops" => object!("a" => 1, "b" => 3, "c" => 5),
                    "literal" => object!("default" => true),
                )
            );
            Ok(())
        }

        #[test]
        fn only_local_parameters_can_satisfy_conditions() -> Result<()> {
            let root = tempfile::tempdir()?;
            let overlays = root.path().join("overlays");
            std::fs::create_dir(&overlays)?;
            std::fs::write(
                overlays.join("fight.toml"),
                "client_type = 'YoStarJP'\nmedicine = 1",
            )?;
            let config = toml::from_str::<TaskConfigTemplate>(
                r#"
                client_type = "Official"
                [[tasks]]
                type = "Fight"
                [tasks.params]
                stone = { deps = { client_type = "YoStarJP" }, default = 10 }
                times = 1
                medicine = { deps = { times = 2 }, default = 3 }
            "#,
            )?
            .init(root.path())?;
            assert_eq!(
                config.tasks[0].params,
                object!(
                    "client_type" => "Official", "times" => 1, "medicine" => 1,
                )
            );
            Ok(())
        }

        #[test]
        fn only_selected_tasks_require_valid_overlays() -> Result<()> {
            let root = tempfile::tempdir()?;
            let overlays = root.path().join("overlays");
            std::fs::create_dir(&overlays)?;
            let config = |text| -> Result<TaskConfig> {
                toml::from_str::<TaskConfigTemplate>(text)?.init(root.path())
            };
            let fight = r#"tasks = [{ type = "Fight" }]"#;
            assert_eq!(config(fight)?.tasks.len(), 1);
            std::fs::write(overlays.join("fight.toml"), "stone = 1")?;
            std::fs::write(overlays.join("fight.json"), "{")?;
            let err = config(fight).unwrap_err();
            assert!(
                err.to_string()
                    .contains(&overlays.join("fight").display().to_string())
            );
            assert!(err.is::<serde_json::Error>());
            let skipped = config(
                r#"
                [[tasks]]
                type = "Fight"
                [[tasks.variants]]
                condition = { type = "Not", condition = { type = "Always" } }
                [[tasks]]
                type = "Fight"
                params = { enable = true }
                [[tasks.variants]]
                params = { enable = { default = false } }
                [[tasks.variants]]
                params = { enable = true }
            "#,
            )?;
            assert_eq!(skipped.tasks.len(), 1);
            assert_eq!(skipped.tasks[0].params.get_typed("enable"), Some(false));
            Ok(())
        }

        #[test]
        fn only_enabled_tasks_supply_overlay_client_defaults() -> Result<()> {
            let root = tempfile::tempdir()?;
            let overlays = root.path().join("overlays");
            std::fs::create_dir(&overlays)?;
            std::fs::write(
                overlays.join("startup.toml"),
                "enable = false\nclient_type = 'YoStarKR'",
            )?;
            std::fs::write(overlays.join("fight.toml"), "client_type = 'YoStarJP'")?;
            let tasks = r#"
                [[tasks]]
                type = "StartUp"
                [[tasks]]
                type = "Fight"
                [tasks.params]
                times = 1
                client_type = { deps = { times = 2 }, default = "YoStarKR" }
            "#;
            let config = toml::from_str::<TaskConfigTemplate>(tasks)?.init(root.path())?;
            assert_eq!(config.client_type, ClientType::YoStarJP);
            let tasks = format!(
                "{tasks}\n[[tasks]]\ntype = 'CloseDown'\nparams = {{ client_type = 'YoStarEN' }}"
            );
            let config = toml::from_str::<TaskConfigTemplate>(&tasks)?.init(root.path())?;
            assert_eq!(config.client_type, ClientType::YoStarEN);
            Ok(())
        }

        #[test]
        fn inferred_app_actions_enable_later_tasks_with_or_without_overlays() -> Result<()> {
            let root = tempfile::tempdir()?;
            let init = |start_params| -> Result<TaskConfig> {
                let config = TaskConfigTemplate {
                    startup: None,
                    closedown: None,
                    client_type: None,
                    tasks: vec![
                        TaskTemplate::new(StartUp, start_params),
                        TaskTemplate::new(StartUp, template!("enable" => false)),
                        TaskTemplate::new(CloseDown, template!()),
                        TaskTemplate::new(CloseDown, template!("enable" => false)),
                    ],
                }
                .init(root.path())?;
                assert!(config.start_app && config.close_app);
                assert!(determine_start_app(&config.tasks[1].params));
                assert!(determine_close_app(&config.tasks[3].params));
                Ok(config)
            };
            init(template!("start_game_enabled" => true))?;

            let overlays = root.path().join("overlays");
            std::fs::create_dir(&overlays)?;
            std::fs::write(
                overlays.join("startup.toml"),
                "start_game_enabled = true\naccount_name = 'test'",
            )?;
            std::fs::write(overlays.join("closedown.toml"), "extra = 1")?;
            let config = init(template!())?;
            assert_eq!(
                config.tasks[1].params.get_typed("account_name"),
                Some("test")
            );
            assert_eq!(config.tasks[3].params.get_typed("extra"), Some(1));
            Ok(())
        }

        #[test]
        fn automatic_tasks_inherit_overlays_and_respect_explicit_client() -> Result<()> {
            let root = tempfile::tempdir()?;
            let overlays = root.path().join("overlays");
            std::fs::create_dir(&overlays)?;
            std::fs::write(
                overlays.join("startup.toml"),
                r#"
                start_game_enabled = false
                enable = false
                account_name = "test"
                client_type = "YoStarJP"
            "#,
            )?;
            std::fs::write(overlays.join("closedown.toml"), "enable = false\nextra = 1")?;
            for (task, expected) in [
                (r#"tasks = [{ type = "Fight" }]"#, ClientType::YoStarJP),
                (
                    r#"tasks = [{ type = "Fight", variants = [{ params = { client_type = "YoStarEN" } }] }]"#,
                    ClientType::YoStarEN,
                ),
                ("client_type = 'Official'\ntasks = []", ClientType::Official),
            ] {
                let config = toml::from_str::<TaskConfigTemplate>(&format!(
                    "startup = true\nclosedown = true\n{task}"
                ))?
                .init(root.path())?;
                assert!(config.start_app && config.close_app);
                assert_eq!(config.client_type, expected);
                for task in &config.tasks {
                    assert_eq!(
                        task.params.get_typed("client_type"),
                        Some(expected.to_str())
                    );
                }
                let first = &config.tasks[0];
                assert_eq!(first.task_type, StartUp);
                assert!(determine_start_app(&first.params));
                assert_eq!(first.params.get_typed("account_name"), Some("test"));
                let last = config.tasks.last().unwrap();
                assert_eq!(last.task_type, CloseDown);
                assert!(determine_close_app(&last.params));
                assert_eq!(last.params.get_typed("extra"), Some(1));
            }
            Ok(())
        }

        mod serde {
            use condition::TimeOffset;
            use jiff::civil::{Weekday, date, time};
            use maa_value::userinput::{BoolInput, Input, SelectD};

            use super::*;

            fn example_task_config() -> TaskConfigTemplate {
                use ClientType::*;

                let mut task_list = Vec::new();

                task_list.push(TaskTemplate::new(
                    StartUp,
                    template!(
                        "start_game_enabled" => BoolInput::new(
                            Some(true),
                        ).with_description("start the game"),
                        "client_type" if "start_game_enabled" == true =>
                            SelectD::<String>::from_iter(
                                [
                                    Official.to_str(),
                                    YoStarEN.to_str(),
                                    YoStarJP.to_str(),
                                ],
                                None,
                            ).unwrap().with_description("a client type"),
                    ),
                ));

                task_list.push(
                    TaskTemplate::new(Fight, template!())
                        .with_name("Fight Daily".to_string())
                        .with_strategy(Strategy::Merge)
                        .with_variants(vec![
                            TaskVariant {
                                condition: Condition::Weekday {
                                    weekdays: vec![Weekday::Sunday],
                                    timezone: TimeOffset::Local,
                                },
                                params: template!("medicine" => 5, "medicine_expire_days" => 1),
                            },
                            TaskVariant {
                                condition: Condition::Always,
                                params: template!(
                                    "stage" => Input::new(
                                        Some("1-7".to_string()),
                                    ).with_description("a stage to fight"),
                                ),
                            },
                            TaskVariant {
                                condition: Condition::Weekday {
                                    weekdays: vec![
                                        Weekday::Tuesday,
                                        Weekday::Thursday,
                                        Weekday::Saturday,
                                    ],
                                    timezone: TimeOffset::Client(ClientType::Official),
                                },
                                params: template!("stage" => "CE-6"),
                            },
                            TaskVariant {
                                condition: Condition::DateTime {
                                    start: Some(date(2023, 8, 1).at(16, 0, 0, 0)),
                                    end: Some(date(2023, 8, 21).at(3, 59, 59, 0)),
                                    timezone: TimeOffset::TimeZone(8),
                                },
                                params: template!(
                                    "stage" => SelectD::<String>::from_iter(
                                        [
                                            "SL-6",
                                            "SL-7",
                                            "SL-8",
                                        ],
                                        std::num::NonZero::new(2),
                                    ).unwrap()
                                    .with_description("a stage to fight in summer event")
                                    .with_allow_custom(true),
                                ),
                            },
                        ]),
                );

                task_list.push(
                    TaskTemplate::new(
                        Mall,
                        template!(
                            "shopping" => true,
                            "credit_fight" => true,
                            "buy_first" => [
                                "招聘许可",
                                "龙门币",
                            ],
                            "blacklist" => [
                                "碳",
                                "家具",
                                "加急许可",
                            ],
                        ),
                    )
                    .with_variants(vec![TaskVariant {
                        condition: Condition::Time {
                            start: Some(time(16, 0, 0, 0)),
                            end: None,
                            timezone: TimeOffset::Local,
                        },
                        params: template!(),
                    }]),
                );

                task_list.push(TaskTemplate::new(CloseDown, template!()));

                TaskConfigTemplate {
                    client_type: None,
                    startup: None,
                    closedown: None,
                    tasks: task_list,
                }
            }

            #[test]
            fn json() {
                let task_config: TaskConfigTemplate = serde_json::from_reader(
                    std::fs::File::open("./config_examples/tasks/daily.json").unwrap(),
                )
                .unwrap();
                assert_eq!(task_config.tasks, example_task_config().tasks)
            }

            #[test]
            fn toml() {
                let task_config: TaskConfigTemplate = toml::from_str(
                    &std::fs::read_to_string("./config_examples/tasks/daily.toml").unwrap(),
                )
                .unwrap();
                assert_eq!(task_config.tasks, example_task_config().tasks)
            }

            #[test]
            fn yaml() {
                let task_config: TaskConfigTemplate = yaml_serde::from_reader(
                    std::fs::File::open("./config_examples/tasks/daily.yml").unwrap(),
                )
                .unwrap();
                assert_eq!(task_config.tasks, example_task_config().tasks)
            }
        }

        #[test]
        fn init() {
            use ClientType::*;

            let root = tempfile::tempdir().unwrap();
            // Default client type is Official
            assert_eq!(
                TaskConfigTemplate {
                    client_type: None,
                    startup: None,
                    closedown: None,
                    tasks: vec![],
                }
                .init(root.path())
                .unwrap(),
                TaskConfig {
                    client_type: Official,
                    start_app: false,
                    close_app: false,
                    tasks: vec![],
                }
            );

            // No active tasks will be skipped
            assert_eq!(
                TaskConfigTemplate {
                    client_type: None,
                    startup: None,
                    closedown: None,
                    tasks: vec![
                        TaskTemplate::new(StartUp, template!("start_game_enabled" => true))
                            .with_variants(vec![TaskVariant {
                                condition: Condition::Not {
                                    condition: Box::new(Condition::Always),
                                },
                                params: template!(),
                            }]),
                    ],
                }
                .init(root.path())
                .unwrap(),
                TaskConfig {
                    client_type: Official,
                    start_app: false,
                    close_app: false,
                    tasks: vec![],
                }
            );

            assert_eq!(
                TaskConfigTemplate {
                    client_type: None,
                    startup: None,
                    closedown: None,
                    tasks: vec![
                        TaskTemplate::new(
                            StartUp,
                            template!(
                                "start_game_enabled" => true,
                                "client_type" => "YoStarEN",
                            )
                        )
                        .with_name(String::from("StartUp"))
                    ],
                }
                .init(root.path())
                .unwrap(),
                TaskConfig {
                    client_type: YoStarEN,
                    start_app: true,
                    close_app: false,
                    tasks: vec![
                        Task::new(
                            StartUp,
                            template!(
                                "start_game_enabled" => true,
                                "client_type" => "YoStarEN",
                            )
                            .resolve()
                            .unwrap()
                        )
                        .with_name(String::from("StartUp"))
                    ]
                }
            );

            assert_eq!(
                TaskConfigTemplate {
                    client_type: None,
                    startup: None,
                    closedown: None,
                    tasks: vec![TaskTemplate::new(
                        StartUp,
                        template!(
                            "start_game_enabled" => false,
                            "client_type" => "YoStarEN",
                        )
                    )],
                }
                .init(root.path())
                .unwrap(),
                TaskConfig {
                    client_type: YoStarEN,
                    start_app: false,
                    close_app: false,
                    tasks: vec![Task::new(
                        StartUp,
                        template!(
                            "start_game_enabled" => false,
                            "client_type" => "YoStarEN",
                        )
                        .resolve()
                        .unwrap()
                    )]
                }
            );

            // Process CloseDown task
            assert_eq!(
                TaskConfigTemplate {
                    client_type: None,
                    startup: None,
                    closedown: None,
                    tasks: vec![TaskTemplate::new(
                        CloseDown,
                        template!("client_type" => "YoStarEN")
                    )],
                }
                .init(root.path())
                .unwrap(),
                TaskConfig {
                    client_type: YoStarEN,
                    start_app: false,
                    close_app: true,
                    tasks: vec![Task::new(
                        CloseDown,
                        template!("client_type" => "YoStarEN").resolve().unwrap()
                    )]
                }
            );

            assert_eq!(
                TaskConfigTemplate {
                    client_type: None,
                    startup: None,
                    closedown: None,
                    tasks: vec![TaskTemplate::new(
                        CloseDown,
                        template!(
                            "enable" => false,
                            "client_type" => "YoStarEN",
                        )
                    )],
                }
                .init(root.path())
                .unwrap(),
                TaskConfig {
                    client_type: YoStarEN,
                    start_app: false,
                    close_app: false,
                    tasks: vec![Task::new(
                        CloseDown,
                        template!(
                            "enable" => false,
                            "client_type" => "YoStarEN",
                        )
                        .resolve()
                        .unwrap()
                    )]
                }
            );

            assert_eq!(
                TaskConfigTemplate {
                    client_type: None,
                    startup: None,
                    closedown: None,
                    tasks: vec![TaskTemplate::new(CloseDown, template!())],
                }
                .init(root.path())
                .unwrap(),
                TaskConfig {
                    client_type: Official,
                    start_app: false,
                    close_app: true,
                    tasks: vec![Task::new(
                        CloseDown,
                        template!("client_type" => "Official").resolve().unwrap()
                    )]
                }
            );

            assert_eq!(
                TaskConfigTemplate {
                    client_type: None,
                    startup: None,
                    closedown: None,
                    tasks: vec![TaskTemplate::new(
                        Fight,
                        template!("client_type" => "YoStarEN")
                    )],
                }
                .init(root.path())
                .unwrap(),
                TaskConfig {
                    client_type: YoStarEN,
                    start_app: false,
                    close_app: false,
                    tasks: vec![Task::new(
                        Fight,
                        template!("client_type" => "YoStarEN").resolve().unwrap()
                    )]
                }
            );

            assert_eq!(
                TaskConfigTemplate {
                    client_type: None,
                    startup: None,
                    closedown: None,
                    tasks: vec![
                        TaskTemplate::new(
                            StartUp,
                            template!(
                                "start_game_enabled" => true,
                                "client_type" => "Official",
                            ),
                        ),
                        TaskTemplate::new(Fight, template!("stage" => "1-7")),
                        TaskTemplate::new(CloseDown, template!()),
                    ],
                }
                .init(root.path())
                .unwrap(),
                TaskConfig {
                    client_type: Official,
                    start_app: true,
                    close_app: true,
                    tasks: vec![
                        Task::new(
                            StartUp,
                            template!(
                                "client_type" => "Official",
                                "start_game_enabled" => true,
                            )
                            .resolve()
                            .unwrap()
                        ),
                        Task::new(
                            Fight,
                            template!(
                                "stage" => "1-7",
                                "client_type" => "Official",
                            )
                            .resolve()
                            .unwrap()
                        ),
                        Task::new(
                            CloseDown,
                            template!("client_type" => "Official").resolve().unwrap()
                        ),
                    ]
                }
            );

            assert_eq!(
                TaskConfigTemplate {
                    client_type: Some(Official),
                    startup: Some(true),
                    closedown: Some(true),
                    tasks: vec![
                        TaskTemplate::new(StartUp, template!( "start_game_enabled" => false)),
                        TaskTemplate::new(Fight, template!("stage" => "1-7")),
                        TaskTemplate::new(CloseDown, template!("enable" => false)),
                    ],
                }
                .init(root.path())
                .unwrap(),
                TaskConfig {
                    client_type: Official,
                    start_app: true,
                    close_app: true,
                    tasks: vec![
                        Task::new(
                            StartUp,
                            template!(
                                "enable" => true,
                                "client_type" => "Official",
                                "start_game_enabled" => true,
                            )
                            .resolve()
                            .unwrap()
                        ),
                        Task::new(
                            Fight,
                            template!(
                                "stage" => "1-7",
                                "client_type" => "Official",
                            )
                            .resolve()
                            .unwrap()
                        ),
                        Task::new(
                            CloseDown,
                            template!(
                                "enable" => true,
                                "client_type" => "Official",
                            )
                            .resolve()
                            .unwrap()
                        ),
                    ]
                },
            );

            assert_eq!(
                TaskConfigTemplate {
                    client_type: None,
                    startup: Some(true),
                    closedown: Some(true),
                    tasks: vec![TaskTemplate::new(Fight, template!("stage" => "1-7"))],
                }
                .init(root.path())
                .unwrap(),
                TaskConfig {
                    client_type: Official,
                    start_app: true,
                    close_app: true,
                    tasks: vec![
                        Task::new(
                            StartUp,
                            template!(
                                "client_type" => "Official",
                                "start_game_enabled" => true,
                            )
                            .resolve()
                            .unwrap()
                        ),
                        Task::new(
                            Fight,
                            template!(
                                "stage" => "1-7",
                                "client_type" => "Official",
                            )
                            .resolve()
                            .unwrap()
                        ),
                        Task::new(
                            CloseDown,
                            template!("client_type" => "Official").resolve().unwrap(),
                        ),
                    ]
                },
            );

            assert_eq!(
                TaskConfigTemplate {
                    client_type: Some(YoStarEN),
                    startup: Some(true),
                    closedown: Some(true),
                    tasks: vec![TaskTemplate::new(Fight, template!("stage" => "1-7"))],
                }
                .init(root.path())
                .unwrap(),
                TaskConfig {
                    client_type: YoStarEN,
                    start_app: true,
                    close_app: true,
                    tasks: vec![
                        Task::new(
                            StartUp,
                            template!(
                                "start_game_enabled" => true,
                                "client_type" => "YoStarEN",
                            )
                            .resolve()
                            .unwrap()
                        ),
                        Task::new(
                            Fight,
                            template!(
                                "stage" => "1-7",
                                "client_type" => "YoStarEN",
                            )
                            .resolve()
                            .unwrap()
                        ),
                        Task::new(
                            CloseDown,
                            template!("client_type" => "YoStarEN").resolve().unwrap(),
                        ),
                    ]
                }
            );

            // Conflicting client type
            assert_eq!(
                TaskConfigTemplate {
                    client_type: Some(Official),
                    startup: None,
                    closedown: None,
                    tasks: vec![
                        TaskTemplate::new(StartUp, template!("client_type" => "YoStarEN")),
                        TaskTemplate::new(CloseDown, template!("client_type" => "YoStarJP")),
                    ],
                }
                .init(root.path())
                .unwrap(),
                TaskConfig {
                    client_type: Official,
                    start_app: false,
                    close_app: true,
                    tasks: vec![
                        Task::new(
                            StartUp,
                            template!("client_type" => "Official").resolve().unwrap()
                        ),
                        Task::new(
                            CloseDown,
                            template!("client_type" => "Official").resolve().unwrap()
                        ),
                    ]
                }
            );

            // Filename will be converted to absolute path
            #[cfg(unix)]
            assert_eq!(
                TaskConfigTemplate {
                    client_type: None,
                    startup: None,
                    closedown: None,
                    tasks: vec![
                        TaskTemplate::new(Infrast, template!("filename" => "daily.json")),
                        TaskTemplate::new(Infrast, template!("filename" => "/tmp/daily.json")),
                    ],
                }
                .init(root.path())
                .unwrap(),
                TaskConfig {
                    client_type: Official,
                    start_app: false,
                    close_app: false,
                    tasks: vec![
                        Task::new(
                            Infrast,
                            template!("filename" => dirs::abs_config("daily.json", Some("infrast")).unwrap()??).resolve().unwrap(),
                        ),
                        Task::new(Infrast, template!("filename" => "/tmp/daily.json").resolve().unwrap())
                    ]
                }
            );
        }

        #[test]
        fn new_task() {
            let task =
                Task::new(Fight, object!("stage" => "1-7")).with_name("Fight Daily".to_string());
            assert_eq!(task.name_or_default(), "Fight Daily");
            assert_eq!(task.task_type, Fight);
            assert_eq!(
                &task.params,
                &template!("stage" => "1-7").resolve().unwrap()
            );
            assert_eq!(task.name, Some(String::from("Fight Daily")));

            let task = Task::new(Fight, object!("stage" => "1-7"));
            assert_eq!(task.name_or_default(), "Fight");
            assert_eq!(task.task_type, Fight);
            assert_eq!(
                &task.params,
                &template!("stage" => "1-7").resolve().unwrap()
            );
            assert_eq!(task.name, None);
        }

        #[test]
        fn new_task_config() {
            fn assert_new_task_config(
                task_type: TaskType,
                params: MAAValue,
                client_type: ClientType,
                start_app: bool,
                close_app: bool,
            ) {
                let expected_params = params.clone();
                let task_config = TaskConfig::new_with_task(Task::new(task_type, params)).unwrap();

                assert_eq!(task_config.client_type, client_type);
                assert_eq!(task_config.start_app, start_app);
                assert_eq!(task_config.close_app, close_app);
                assert_eq!(task_config.tasks.len(), 1);

                let task = &task_config.tasks[0];
                assert_eq!(task.name, None);
                assert_eq!(task.task_type, task_type);
                assert_eq!(task.params, expected_params);
            }

            assert_new_task_config(StartUp, object!(), ClientType::Official, false, false);

            assert_new_task_config(
                StartUp,
                object!(
                    "start_game_enabled" => true,
                    "client_type" => "YoStarEN",
                ),
                ClientType::YoStarEN,
                true,
                false,
            );

            assert_new_task_config(
                StartUp,
                object!(
                    "enable" => false,
                    "start_game_enabled" => true,
                    "client_type" => "YoStarJP",
                ),
                ClientType::YoStarJP,
                false,
                false,
            );

            assert_new_task_config(CloseDown, object!(), ClientType::Official, false, true);

            assert_new_task_config(
                CloseDown,
                object!(
                    "enable" => false,
                    "client_type" => "YoStarEN",
                ),
                ClientType::YoStarEN,
                false,
                false,
            );

            assert_new_task_config(
                Fight,
                object!(
                    "stage" => "1-7",
                    "client_type" => "YoStarEN",
                ),
                ClientType::YoStarEN,
                false,
                false,
            );

            assert_new_task_config(
                Fight,
                object!("stage" => "1-7"),
                ClientType::Official,
                false,
                false,
            );

            #[cfg(unix)]
            assert_eq!(
                TaskConfig::new_with_task(Task::new(Infrast, object!("filename" => "daily.json")))
                    .unwrap()
                    .tasks[0]
                    .params,
                template!(
                    "filename" => dirs::abs_config("daily.json", Some("infrast")).unwrap()??
                )
                .resolve()
                .unwrap()
            );

            #[cfg(unix)]
            assert_eq!(
                TaskConfig::new_with_task(Task::new(
                    Infrast,
                    object!("filename" => "/tmp/daily.json")
                ))
                .unwrap()
                .tasks[0]
                    .params,
                template!("filename" => "/tmp/daily.json")
                    .resolve()
                    .unwrap()
            );

            assert!(
                TaskConfig::new_with_task(Task::new(
                    StartUp,
                    object!("client_type" => "NotAClientType"),
                ))
                .is_err()
            );

            assert!(
                TaskConfig::new_with_task(Task::new(
                    CloseDown,
                    object!("client_type" => "NotAClientType"),
                ))
                .is_err()
            );

            assert!(
                TaskConfig::new_with_task(Task::new(
                    Fight,
                    object!(
                        "stage" => "1-7",
                        "client_type" => "NotAClientType",
                    ),
                ))
                .is_err()
            );
        }
    }
}
