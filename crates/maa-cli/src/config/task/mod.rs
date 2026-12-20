mod client_type;
pub use client_type::ClientType;

mod condition;
use std::path::PathBuf;

use anyhow::{Context, Result};
pub use condition::{Condition, TimeOffset, remainder_of_day_mod};
use maa_json_ext::{MapOps, Value, insert, object};
use maa_str_ext::ToUtf8String;
use maa_task_params_v1::value::MAAValueTemplate;
use maa_types::TaskType;
use serde::Deserialize;

use crate::dirs;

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

    pub fn params(&self) -> &MAAValueTemplate {
        &self.params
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

// Constructor for Task
#[cfg(test)]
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

impl TaskTemplate {
    pub fn task_type(&self) -> TaskType {
        self.task_type
    }

    pub fn is_active(&self) -> bool {
        if self.variants.is_empty() {
            return true;
        }
        for variant in self.variants.iter() {
            if variant.is_active() {
                return true;
            }
        }
        false
    }

    pub fn params(&self) -> MAAValueTemplate {
        let mut params = self.params.clone();
        for variant in &self.variants {
            if variant.is_active() {
                params.merge_from(variant.params());
                if matches!(self.strategy, Strategy::First) {
                    break;
                }
            }
        }
        params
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
    pub fn init(&self) -> anyhow::Result<TaskConfig> {
        let mut startup = self.startup;
        let mut closedown = self.closedown;
        let mut client_type = self.client_type;

        let mut tasks: Vec<Task> = Vec::new();
        let mut prepend_startup = startup.unwrap_or(false);
        let mut append_closedown = closedown.unwrap_or(false);

        use TaskType::*;

        for task in self.tasks.iter() {
            if !task.is_active() {
                continue;
            }

            let task_type = task.task_type();
            let mut params = task.params().resolve()?;
            if matches!(task_type, StartUp | CloseDown | Fight | Recruit) && !params.is_object() {
                anyhow::bail!("{task_type} params must be an object");
            }

            // If startup task is not enabled, enable it automatically
            match task_type {
                StartUp => {
                    let start_game = determine_start_app(&params);

                    match (start_game, startup) {
                        (true, None) => {
                            startup = Some(true);
                        }
                        (false, Some(true)) => {
                            insert!(params, "enable" => true, "start_game_enabled" => true);
                        }
                        _ => {}
                    }

                    prepend_startup = false;
                }
                CloseDown => {
                    let close_game = determine_close_app(&params);
                    match (close_game, closedown) {
                        // If closedown task is enabled, enable closedown automatically
                        (true, None) => {
                            closedown = Some(true);
                        }
                        // If closedown is enabled manually, enable closedown task automatically
                        (false, Some(true)) => {
                            insert!(params, "enable" => true);
                        }
                        _ => {}
                    }

                    append_closedown = false;
                }
                _ => {}
            }

            normalize_task_params(task_type, &mut params)?;

            let client_type_str = params.get("client_type").and_then(|v| v.as_str());

            let task_client_type = if let Some(s) = client_type_str {
                Some(s.parse()?)
            } else {
                None
            };

            // Get client type from task params
            match (task_client_type, client_type) {
                (Some(t), None) => client_type = Some(t),
                (Some(t1), Some(t2)) if t1 != t2 => {
                    log::warn!(
                        "Task {} has client_type {}, but the client type is set to {} in previous tasks or config",
                        task.name.as_deref().unwrap_or_else(|| task_type.to_str()),
                        t1,
                        t2,
                    )
                }
                _ => {}
            }

            let mut inited_task = Task::new(task_type, params);

            if let Some(name) = &task.name {
                inited_task = inited_task.with_name(name.to_owned());
            }

            tasks.push(inited_task)
        }

        let client_type = client_type.unwrap_or_default();

        // If client type is set in any task, set client type in all tasks automatically
        for task in tasks.iter_mut() {
            let task_type = task.task_type;
            let params = &mut task.params;

            // Set client type in task automatically
            if matches!(task_type, StartUp | Fight | CloseDown) {
                insert!(*params, "client_type" => client_type.to_str());
            }

            if matches!(task_type, Fight | Recruit) && params.get("server").is_none() {
                insert!(*params, "server" => @if_some client_type.server_report());
            }
        }

        if prepend_startup {
            tasks.insert(
                0,
                Task::new(
                    TaskType::StartUp,
                    object!(
                        "start_game_enabled" => true,
                        "client_type" => client_type.to_string(),
                    ),
                ),
            );
        }

        if append_closedown {
            tasks.push(Task::new(
                TaskType::CloseDown,
                object!("client_type" => client_type.to_string()),
            ));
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

fn determine_start_app(params: &Value) -> bool {
    params.get_or("enable", true) && params.get_or("start_game_enabled", false)
}

fn determine_close_app(params: &Value) -> bool {
    params.get_or("enable", true)
}

fn normalize_task_params(task_type: TaskType, params: &mut Value) -> Result<()> {
    // For any task that has a filename parameter and the filename parameter is
    // not an absolute path, treat it as relative to the config directory.
    if let Some(value) = params.get_mut("filename") {
        let file = PathBuf::from(value.as_str().context("filename must be a string")?);
        let sub_dir = task_type.to_str().to_lowercase();
        if let Some(path) = dirs::abs_config(file, Some(sub_dir)) {
            *value = Value::String(path.to_utf8_string()?);
        }
    }

    Ok(())
}

#[cfg_attr(test, derive(PartialEq, Debug))]
pub struct Task {
    pub name: Option<String>,
    pub task_type: TaskType,
    pub params: Value,
}

impl Task {
    pub const fn new(task_type: TaskType, params: Value) -> Self {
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

    fn params(value: Value) -> MAAValueTemplate {
        // These fixtures contain only literal v1 parameters.
        serde_json::from_value(value).expect("valid v1 parameters")
    }

    mod task {
        use super::*;

        #[test]
        fn is_active() {
            fn test_with_veriants(variants: Vec<TaskVariant>, expected: bool) {
                assert_eq!(
                    TaskTemplate::new(TaskType::StartUp, MAAValueTemplate::default())
                        .with_variants(variants)
                        .is_active(),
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
                TaskTemplate::new(TaskType::StartUp, MAAValueTemplate::default()).task_type(),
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

                assert_eq!(task.params(), expected);
            }

            test_with_variants(
                params(object!("a" => 1)),
                Strategy::First,
                vec![],
                params(object!("a" => 1)),
            );

            test_with_variants(
                params(object!("a" => 1)),
                Strategy::First,
                vec![MAAValueTemplate::default()],
                params(object!("a" => 1)),
            );

            test_with_variants(
                MAAValueTemplate::default(),
                Strategy::First,
                vec![params(object!("a" => 1))],
                params(object!("a" => 1)),
            );

            test_with_variants(
                params(object!("a" => 1)),
                Strategy::First,
                vec![params(object!("b" => 2))],
                params(object!("a" => 1, "b" => 2)),
            );

            test_with_variants(
                params(object!("a" => 1)),
                Strategy::First,
                vec![params(object!("a" => 2))],
                params(object!("a" => 2)),
            );

            test_with_variants(
                params(object!("a" => 1)),
                Strategy::First,
                vec![params(object!("a" => 2)), params(object!("a" => 3))],
                params(object!("a" => 2)),
            );

            test_with_variants(
                params(object!("a" => 1)),
                Strategy::Merge,
                vec![params(object!("a" => 2)), params(object!("a" => 3))],
                params(object!("a" => 3)),
            );

            test_with_variants(
                params(object!("a" => 1)),
                Strategy::First,
                vec![params(object!("a" => 2)), params(object!("b" => 4))],
                params(object!("a" => 2)),
            );

            test_with_variants(
                params(object!("a" => 1)),
                Strategy::Merge,
                vec![params(object!("a" => 2)), params(object!("b" => 4))],
                params(object!("a" => 2, "b" => 4)),
            );

            assert_eq!(
                {
                    let mut task =
                        TaskTemplate::new(TaskType::StartUp, params(object!("a" => 1, "c" => 5)))
                            .with_strategy(Strategy::First);
                    task.push_variant(TaskVariant {
                        condition: Condition::Not {
                            condition: Box::new(Condition::Always),
                        },
                        params: params(object!("a" => 2)),
                    });
                    task.push_variant(TaskVariant {
                        condition: Condition::Always,
                        params: params(object!("a" => 3, "b" => 4)),
                    });
                    task.params()
                },
                params(object!("a" => 3, "b" => 4, "c" => 5)),
            );
        }
    }

    mod task_config {
        use TaskType::*;

        use super::*;

        mod serde {
            use condition::TimeOffset;
            use jiff::civil::{Weekday, date, time};
            use maa_task_params_v1::userinput::{BoolInput, Input, SelectD};

            use super::*;

            fn example_task_config() -> TaskConfigTemplate {
                use ClientType::*;

                let mut task_list = Vec::new();

                // Construct the expected inputs independently of the configuration parser.
                let mut startup = MAAValueTemplate::default();
                startup.insert(
                    "start_game_enabled",
                    BoolInput::new(Some(true))
                        .with_description("start the game")
                        .into(),
                );
                let client = SelectD::<String>::from_iter(
                    [Official.to_str(), YoStarEN.to_str(), YoStarJP.to_str()],
                    None,
                )
                .expect("three client choices")
                .with_description("a client type");
                startup.insert("client_type", MAAValueTemplate::Optional {
                    conditions: [("start_game_enabled".to_owned(), true.into())].into(),
                    value: client.into(),
                });
                task_list.push(TaskTemplate::new(StartUp, startup));

                let mut stage = MAAValueTemplate::default();
                stage.insert(
                    "stage",
                    Input::new(Some("1-7".to_owned()))
                        .with_description("a stage to fight")
                        .into(),
                );
                let mut event = MAAValueTemplate::default();
                let choice = SelectD::<String>::from_iter(
                    ["SL-6", "SL-7", "SL-8"],
                    std::num::NonZero::new(2),
                )
                .expect("second of three stage choices")
                .with_description("a stage to fight in summer event")
                .with_allow_custom(true);
                event.insert("stage", choice.into());

                task_list.push(
                    TaskTemplate::new(Fight, MAAValueTemplate::default())
                        .with_name("Fight Daily".to_string())
                        .with_strategy(Strategy::Merge)
                        .with_variants(vec![
                            TaskVariant {
                                condition: Condition::Weekday {
                                    weekdays: vec![Weekday::Sunday],
                                    timezone: TimeOffset::Local,
                                },
                                params: params(
                                    object!("medicine" => 5, "medicine_expire_days" => 1),
                                ),
                            },
                            TaskVariant {
                                condition: Condition::Always,
                                params: stage,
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
                                params: params(object!("stage" => "CE-6")),
                            },
                            TaskVariant {
                                condition: Condition::DateTime {
                                    start: Some(date(2023, 8, 1).at(16, 0, 0, 0)),
                                    end: Some(date(2023, 8, 21).at(3, 59, 59, 0)),
                                    timezone: TimeOffset::TimeZone(8),
                                },
                                params: event,
                            },
                        ]),
                );

                task_list.push(
                    TaskTemplate::new(
                        Mall,
                        params(object!(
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
                        )),
                    )
                    .with_variants(vec![TaskVariant {
                        condition: Condition::Time {
                            start: Some(time(16, 0, 0, 0)),
                            end: None,
                            timezone: TimeOffset::Local,
                        },
                        params: MAAValueTemplate::default(),
                    }]),
                );

                task_list.push(TaskTemplate::new(CloseDown, MAAValueTemplate::default()));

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
        fn init() -> Result<()> {
            use ClientType::*;

            // Default client type is Official
            assert_eq!(
                TaskConfigTemplate {
                    client_type: None,
                    startup: None,
                    closedown: None,
                    tasks: vec![],
                }
                .init()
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
                        TaskTemplate::new(StartUp, params(object!("start_game_enabled" => true)))
                            .with_variants(vec![TaskVariant {
                                condition: Condition::Not {
                                    condition: Box::new(Condition::Always),
                                },
                                params: MAAValueTemplate::default(),
                            }]),
                    ],
                }
                .init()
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
                            params(object!(
                                "start_game_enabled" => true,
                                "client_type" => "YoStarEN",
                            ))
                        )
                        .with_name(String::from("StartUp"))
                    ],
                }
                .init()
                .unwrap(),
                TaskConfig {
                    client_type: YoStarEN,
                    start_app: true,
                    close_app: false,
                    tasks: vec![
                        Task::new(
                            StartUp,
                            object!(
                                "start_game_enabled" => true,
                                "client_type" => "YoStarEN",
                            )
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
                        params(object!(
                            "start_game_enabled" => false,
                            "client_type" => "YoStarEN",
                        ))
                    )],
                }
                .init()
                .unwrap(),
                TaskConfig {
                    client_type: YoStarEN,
                    start_app: false,
                    close_app: false,
                    tasks: vec![Task::new(
                        StartUp,
                        object!(
                            "start_game_enabled" => false,
                            "client_type" => "YoStarEN",
                        )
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
                        params(object!("client_type" => "YoStarEN"))
                    )],
                }
                .init()
                .unwrap(),
                TaskConfig {
                    client_type: YoStarEN,
                    start_app: false,
                    close_app: true,
                    tasks: vec![Task::new(CloseDown, object!("client_type" => "YoStarEN"))]
                }
            );

            assert_eq!(
                TaskConfigTemplate {
                    client_type: None,
                    startup: None,
                    closedown: None,
                    tasks: vec![TaskTemplate::new(
                        CloseDown,
                        params(object!(
                            "enable" => false,
                            "client_type" => "YoStarEN",
                        ))
                    )],
                }
                .init()
                .unwrap(),
                TaskConfig {
                    client_type: YoStarEN,
                    start_app: false,
                    close_app: false,
                    tasks: vec![Task::new(
                        CloseDown,
                        object!(
                            "enable" => false,
                            "client_type" => "YoStarEN",
                        )
                    )]
                }
            );

            assert_eq!(
                TaskConfigTemplate {
                    client_type: None,
                    startup: None,
                    closedown: None,
                    tasks: vec![TaskTemplate::new(CloseDown, MAAValueTemplate::default())],
                }
                .init()
                .unwrap(),
                TaskConfig {
                    client_type: Official,
                    start_app: false,
                    close_app: true,
                    tasks: vec![Task::new(CloseDown, object!("client_type" => "Official"))]
                }
            );

            assert_eq!(
                TaskConfigTemplate {
                    client_type: None,
                    startup: None,
                    closedown: None,
                    tasks: vec![TaskTemplate::new(
                        Fight,
                        params(object!("client_type" => "YoStarEN"))
                    )],
                }
                .init()
                .unwrap(),
                TaskConfig {
                    client_type: YoStarEN,
                    start_app: false,
                    close_app: false,
                    tasks: vec![Task::new(
                        Fight,
                        object!("client_type" => "YoStarEN", "server" => "US")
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
                            params(object!(
                                "start_game_enabled" => true,
                                "client_type" => "Official",
                            )),
                        ),
                        TaskTemplate::new(Fight, params(object!("stage" => "1-7"))),
                        TaskTemplate::new(CloseDown, MAAValueTemplate::default()),
                    ],
                }
                .init()
                .unwrap(),
                TaskConfig {
                    client_type: Official,
                    start_app: true,
                    close_app: true,
                    tasks: vec![
                        Task::new(
                            StartUp,
                            object!(
                                "client_type" => "Official",
                                "start_game_enabled" => true,
                            )
                        ),
                        Task::new(
                            Fight,
                            object!(
                                "stage" => "1-7",
                                "client_type" => "Official",
                                "server" => "CN",
                            )
                        ),
                        Task::new(CloseDown, object!("client_type" => "Official")),
                    ]
                }
            );

            assert_eq!(
                TaskConfigTemplate {
                    client_type: Some(Official),
                    startup: Some(true),
                    closedown: Some(true),
                    tasks: vec![
                        TaskTemplate::new(StartUp, params(object!("start_game_enabled" => false))),
                        TaskTemplate::new(Fight, params(object!("stage" => "1-7"))),
                        TaskTemplate::new(CloseDown, params(object!("enable" => false))),
                    ],
                }
                .init()
                .unwrap(),
                TaskConfig {
                    client_type: Official,
                    start_app: true,
                    close_app: true,
                    tasks: vec![
                        Task::new(
                            StartUp,
                            object!(
                                "enable" => true,
                                "client_type" => "Official",
                                "start_game_enabled" => true,
                            )
                        ),
                        Task::new(
                            Fight,
                            object!(
                                "stage" => "1-7",
                                "client_type" => "Official",
                                "server" => "CN",
                            )
                        ),
                        Task::new(
                            CloseDown,
                            object!(
                                "enable" => true,
                                "client_type" => "Official",
                            )
                        ),
                    ]
                },
            );

            assert_eq!(
                TaskConfigTemplate {
                    client_type: None,
                    startup: Some(true),
                    closedown: Some(true),
                    tasks: vec![TaskTemplate::new(Fight, params(object!("stage" => "1-7")))],
                }
                .init()
                .unwrap(),
                TaskConfig {
                    client_type: Official,
                    start_app: true,
                    close_app: true,
                    tasks: vec![
                        Task::new(
                            StartUp,
                            object!(
                                "client_type" => "Official",
                                "start_game_enabled" => true,
                            )
                        ),
                        Task::new(
                            Fight,
                            object!(
                                "stage" => "1-7",
                                "client_type" => "Official",
                                "server" => "CN",
                            )
                        ),
                        Task::new(CloseDown, object!("client_type" => "Official"),),
                    ]
                },
            );

            assert_eq!(
                TaskConfigTemplate {
                    client_type: Some(YoStarEN),
                    startup: Some(true),
                    closedown: Some(true),
                    tasks: vec![TaskTemplate::new(Fight, params(object!("stage" => "1-7")))],
                }
                .init()
                .unwrap(),
                TaskConfig {
                    client_type: YoStarEN,
                    start_app: true,
                    close_app: true,
                    tasks: vec![
                        Task::new(
                            StartUp,
                            object!(
                                "start_game_enabled" => true,
                                "client_type" => "YoStarEN",
                            )
                        ),
                        Task::new(
                            Fight,
                            object!(
                                "stage" => "1-7",
                                "client_type" => "YoStarEN",
                                "server" => "US",
                            )
                        ),
                        Task::new(CloseDown, object!("client_type" => "YoStarEN"),),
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
                        TaskTemplate::new(StartUp, params(object!("client_type" => "YoStarEN"))),
                        TaskTemplate::new(CloseDown, params(object!("client_type" => "YoStarJP"))),
                    ],
                }
                .init()
                .unwrap(),
                TaskConfig {
                    client_type: Official,
                    start_app: false,
                    close_app: true,
                    tasks: vec![
                        Task::new(StartUp, object!("client_type" => "Official")),
                        Task::new(CloseDown, object!("client_type" => "Official")),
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
                        TaskTemplate::new(Infrast, params(object!("filename" => "daily.json"))),
                        TaskTemplate::new(
                            Infrast,
                            params(object!("filename" => "/tmp/daily.json"))
                        ),
                    ],
                }
                .init()
                .unwrap(),
                TaskConfig {
                    client_type: Official,
                    start_app: false,
                    close_app: false,
                    tasks: vec![
                        Task::new(
                            Infrast,
                            object!(
                                "filename" => @try_into dirs::config().join("infrast/daily.json")
                            ),
                        ),
                        Task::new(Infrast, object!("filename" => "/tmp/daily.json"))
                    ]
                }
            );
            Ok(())
        }

        #[test]
        fn resolved_params_keep_nested_v1_values() -> Result<()> {
            let input = r#"{
                "tasks": [{
                    "type": "Mall",
                    "params": {
                        "z": {"default": true},
                        "opts": {"threshold": 0.1, "items": [1, 2, 3]},
                        "skipped": {"conditions": {"z": false}, "default": 42}
                    },
                    "variants": [{"params": {"opts": {"items": [4]}}}]
                }]
            }"#;
            let config = serde_json::from_str::<TaskConfigTemplate>(input)?.init()?;
            assert_eq!(
                serde_json::to_string(&config.tasks[0].params)?,
                r#"{"z":true,"opts":{"threshold":0.1,"items":[4]}}"#
            );
            Ok(())
        }

        #[test]
        fn invalid_params_fail_before_automatic_fields_are_inserted() {
            let config = TaskConfigTemplate {
                client_type: None,
                startup: None,
                closedown: None,
                tasks: vec![TaskTemplate::new(Fight, [1, 2].into())],
            };
            assert!(config.init().is_err());
        }

        #[test]
        fn init_report_server() {
            fn server(client_type: ClientType, task_type: TaskType) -> Option<Value> {
                let config = TaskConfigTemplate {
                    client_type: Some(client_type),
                    startup: None,
                    closedown: None,
                    tasks: vec![TaskTemplate::new(task_type, MAAValueTemplate::default())],
                }
                .init()
                .unwrap();
                config.tasks[0].params.get("server").cloned()
            }

            for task_type in [Fight, Recruit] {
                assert_eq!(
                    server(ClientType::YoStarJP, task_type),
                    Some(Value::from("JP"))
                );
                assert_eq!(server(ClientType::Txwy, task_type), None);
            }
            assert_eq!(server(ClientType::YoStarJP, Mall), None);

            let config = TaskConfigTemplate {
                client_type: Some(ClientType::YoStarJP),
                startup: None,
                closedown: None,
                tasks: vec![TaskTemplate::new(Fight, params(object!("server" => "US")))],
            }
            .init()
            .unwrap();
            assert_eq!(config.tasks[0].params.get_typed("server"), Some("US"));
        }

        #[test]
        fn new_task() {
            let task =
                Task::new(Fight, object!("stage" => "1-7")).with_name("Fight Daily".to_string());
            assert_eq!(task.name_or_default(), "Fight Daily");
            assert_eq!(task.task_type, Fight);
            assert_eq!(&task.params, &object!("stage" => "1-7"));
            assert_eq!(task.name, Some(String::from("Fight Daily")));

            let task = Task::new(Fight, object!("stage" => "1-7"));
            assert_eq!(task.name_or_default(), "Fight");
            assert_eq!(task.task_type, Fight);
            assert_eq!(&task.params, &object!("stage" => "1-7"));
            assert_eq!(task.name, None);
        }

        #[test]
        fn new_task_config() -> Result<()> {
            fn assert_new_task_config(
                task_type: TaskType,
                params: Value,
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
                object!(
                    "filename" => @try_into dirs::config().join("infrast/daily.json")
                )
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
                object!("filename" => "/tmp/daily.json")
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
            Ok(())
        }
    }
}
