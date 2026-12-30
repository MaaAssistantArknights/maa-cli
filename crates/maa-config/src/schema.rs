//! Editor schemas for `cli.toml`, version 2 profiles and task files.
//!
//! They are generated from the types that parse the files. Rules that depend on several settings,
//! such as which clients support reports, are only checked by the parser.

#[cfg(test)]
use boon::{Compiler, SchemaIndex, Schemas};
use maa_types::ClientType;
use schemars::{JsonSchema, Schema, SchemaGenerator, generate::SchemaSettings, json_schema};
#[cfg(test)]
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::{cli::CLIConfig, profile::Profile, task::TaskFile};

pub const TIME: &str = r"^\d{1,2}:\d{1,2}(:\d{1,2})?$";
pub const DATE: &str = r"^\d{4}-\d{1,2}-\d{1,2}T\d{1,2}:\d{1,2}(:\d{1,2})?$";

pub fn version(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "const": 2 })
}

pub fn client_type(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "enum": ClientType::VARIANTS })
}

pub fn weekdays(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "array",
        "minItems": 1,
        "items": {
            "enum": [
                "Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun",
                "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday",
            ],
        },
    })
}

pub fn answers(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "object",
        "additionalProperties": { "type": ["string", "number", "boolean"] },
    })
}

/// A required option must have a value, even when its key is present.
fn required(field: &str) -> Value {
    json!({ "required": [field], "properties": { (field): { "not": { "type": "null" } } } })
}

pub fn time_range(schema: &mut Schema) {
    schema.insert(
        "anyOf".into(),
        ["time_from", "time_until"].map(required).into(),
    );
}

pub fn date_range(schema: &mut Schema) {
    schema.insert(
        "anyOf".into(),
        ["date_from", "date_until"].map(required).into(),
    );
}

/// The top-level `tasks` can only be omitted if every session has its own.
pub fn require_tasks(schema: &mut Schema) {
    let tasks = required("tasks");
    let mut sessions = required("sessions");
    sessions["properties"]["sessions"]["items"] = tasks.clone();
    schema.insert("anyOf".into(), json!([tasks, sessions]));
}

/// `resource.source` cannot be combined with the legacy `backend` or `remote` settings.
pub fn single_resource_source(schema: &mut Schema) {
    let legacy = ["backend", "remote"].map(required);
    schema.insert(
        "not".into(),
        json!({ "allOf": [required("source"), { "anyOf": legacy }] }),
    );
}

fn generate<T: JsonSchema>() -> Value {
    let settings = SchemaSettings::draft07();
    let schema = settings.into_generator().into_root_schema_for::<T>();
    schema.to_value()
}

/// Generates the JSON Schemas and their paths relative to the schema directory.
#[cfg(feature = "schema")]
pub fn schemas() -> [(&'static str, Value); 3] {
    [
        ("cli.schema.json", generate::<CLIConfig>()),
        ("v2/profile.schema.json", generate::<Profile>()),
        ("v2/task.schema.json", generate::<TaskFile>()),
    ]
}

#[cfg(test)]
struct Validator {
    schemas: Schemas,
    index: SchemaIndex,
}

#[cfg(test)]
impl Validator {
    fn new<T: JsonSchema>() -> Self {
        let mut compiler = Compiler::new();
        let mut schemas = Schemas::new();
        compiler
            .add_resource("schema.json", generate::<T>())
            .unwrap();
        let index = compiler.compile("schema.json", &mut schemas).unwrap();
        Self { schemas, index }
    }

    fn accepts(&self, file: &Value) -> bool {
        self.schemas.validate(file, self.index).is_ok()
    }
}

/// Checks whether the schema and the parser accept each of the files in YAML.
#[cfg(test)]
#[track_caller]
fn assert_accepted<T: JsonSchema + DeserializeOwned>(
    files: impl IntoIterator<Item = impl AsRef<str>>,
    by_schema: bool,
    by_parser: bool,
) {
    let validator = Validator::new::<T>();
    for file in files {
        let file = file.as_ref();
        let value: Value = yaml_serde::from_str(file).unwrap();
        assert_eq!(validator.accepts(&value), by_schema, "schema:\n{file}");
        let error = serde_json::from_value::<T>(value).err();
        assert_eq!(error.is_none(), by_parser, "{error:?}:\n{file}");
    }
}

#[test]
fn profiles() {
    let profiles = |settings: &[&str]| -> Vec<_> {
        let settings = settings.iter();
        settings
            .map(|settings| format!("version: 2\n{settings}"))
            .collect()
    };
    let valid = profiles(&[
        "device: { type: Generic }",
        "device: { type: MuMu }",
        "device: { type: MuMu, path: ~/MuMu, index: 2, lifecycle: keep }",
        "device: { type: LDPlayer, path: ~/LDPlayer, controller: { type: ADB } }",
        "device: { type: AVD }",
        "device: { type: AVD, controller: { type: ADB } }",
        "device: { type: AVD, address: emulator-5554, sdk_path: ~/sdk, avd_name: demo, lifecycle: auto, window: true, gpu: auto, controller: { type: ModAVD, adb_lite: true } }",
        "\
$schema: ./profile.schema.json
client_type: txwy
account: '1234'
device:
  type: Generic
  address: emulator-5554
  adb_path: adb
  controller:
    type: ADB
    touch_mode: MaaTouch
    adb_lite: true
    config: CompatMac
behavior: { auto_reconnect: never, deployment_with_pause: true }
advanced: { inference_engine: 'webgpu:0', user_resource: true }",
        "\
device: { type: Waydroid, lifecycle: keep, controller: { type: ADB, touch_mode: ADB } }
report: { penguin: { enable: true, id: '1' }, yituliu: { enable: false } }",
        "device: { type: PlayCover, address: '127.0.0.1:1717', controller: { type: PlayTools, screencap_mode: SCK } }",
        "device: { type: MuMuPro, address: '127.0.0.1:16416', controller: { type: ADB, touch_mode: MiniTouch } }",
        "device: { type: Androws, controller: { type: ADB, touch_mode: MaaTouch } }",
        "device: { type: MuMu, path: ~/MuMu, controller: { type: MuMu, touch_mode: MuMu } }",
    ]);
    assert_accepted::<Profile>(valid, true, true);

    let adb = "device: { type: Generic }";
    assert_accepted::<Profile>([adb, &format!("version: 1\n{adb}")], false, false);
    let mut invalid = profiles(&[
        "",
        "device: { address: emulator-5554 }",
        "device: { type: Emulator }",
        "device: { type: ADB }",
        "device: { type: Generic, lifecycle: auto }",
        "device: { type: Generic, controller: {} }",
        "device: { type: Generic, controller: { type: MuMu } }",
        "device: { type: Generic, controller: { type: ADB, touch_mode: MaaFwAdb } }",
        "device: { type: Generic, controller: { type: MaaFw } }",
        "device: { type: Generic, controller: { type: ADB, address: emulator-5554 } }",
        "device: { type: MuMu, path: ~/MuMu, controller: { type: ADB, touch_mode: MuMu } }",
        "device: { type: LDPlayer, path: ~/LDPlayer, controller: { type: LDPlayer, address: emulator-5554 } }",
        "device: { type: MuMu, path: '' }",
        "device: { type: MuMu, path: ~/MuMu, address: '127.0.0.1:16416' }",
        "device: { type: LDPlayer, path: ~/LDPlayer, address: emulator-5554 }",
        "device: { type: LDPlayer, path: ~/LDPlayer, index: -1 }",
        "device: { type: AVD, extras: false }",
        "device: { type: AVD, config: General }",
        "device: { type: AVD, extras: ~/modavd }",
        "device: { type: AVD, adb_path: adb }",
        "device: { type: AVD, avd_name: '' }",
        "device: { type: AVD, touch_mode: MaaTouch }",
        "device: { type: Generic, controller: { type: ADB, touch_mode: Mouse } }",
        "device: { type: Waydroid, address: '127.0.0.1:5555' }",
        "device: { type: PlayCover, adb_path: adb }",
    ]);
    invalid.extend(
        profiles(&[
            "account: 1234",
            "client_type: Global",
            "behavior: { auto_reconnect: true }",
            "report: { penguin: { id: '1' } }",
            "unknown: true",
        ])
        .iter()
        .map(|profile| format!("{profile}\n{adb}")),
    );
    assert_accepted::<Profile>(invalid, false, false);

    let unsupported = profiles(&[
        "device: { type: AVD, lifecycle: keep }",
        "device: { type: AVD, window: false }",
        "device: { type: AVD, gpu: host }",
        "client_type: YoStarEN\naccount: '1234'\ndevice: { type: Generic }",
        "client_type: txwy\nreport: { penguin: { enable: true } }\ndevice: { type: Generic }",
    ]);
    assert_accepted::<Profile>(unsupported, true, false);

    let default = "version: 2\ndevice: { type: Generic }";
    let explicit =
        "version: 2\ndevice: { type: Generic, controller: { type: ADB, touch_mode: MaaTouch } }";
    let parse = |yaml: &str| yaml_serde::from_str::<Profile>(yaml).unwrap();
    assert_eq!(parse(default), parse(explicit));
}

#[test]
fn valid_task_files() {
    let example = include_str!("../../../examples/wpf/gui.new.toml");
    let example: Value = toml::from_str(example).unwrap();
    let files = [
        &example.to_string(),
        "version: 2\ntasks: [{ type: Fight, inputs: { times: {}, stage: { description: Stage } } }]",
        "version: 2\ntasks: [{ type: Fight, params: { enable: null, stage: null }, \
         inputs: { enable: null, times: { default: null }, stage: { default: 1-7 } } }]",
        include_str!("../../../examples/tasks/daily.yaml"),
        "\
$schema: ./task.schema.json
version: 2
start_game: true
close_game: false
tasks:
  - name: daily
    type: Fight
    if: { weekdays: [Mon, Tuesday] }
    params:
      stone: 0
      drops: { '30011': 10 }
    inputs:
      enable: {}
      stage: { id: stage, options: [1-7, { value: CE-6, description: LMD }], default_index: 2 }
      medicine: { default: 1, description: How many }
    overrides:
      - if: { on_side_story: true }
        params: { stage: '' }
      - if: { weekdays: [Sat] }
        params: { stage: CE-6, medicine: 5, times: 2 }
      - if: { weekdays: [Sun] }
        params: { medicine: 0 }
    override_strategy: merge
sessions:
  - account: '1234'
    set: { stage: CE-6 }
  - account: '5678'
    tasks: [{ type: Mall }]",
        "\
version: 2
sessions: [{ account: '1234', tasks: [{ type: Mall }] }]",
        "\
version: 2
tasks:
  - { type: Mall, if: { divisor: 2, remainder: 1, timezone: Local } }
  - { type: Mall, if: { weekdays: [Tue, Thu], timezone: Game } }
  - { type: Mall, if: { time_from: '4:00', timezone: -12 } }
  - { type: Mall, if: { time_from: '16:00:00', time_until: '04:00' } }
  - { type: Mall, if: { date_until: '2026-12-24T16:00:00', timezone: 14 } }
  - { type: Mall, if: { date_from: '2026-12-24T16:00' } }
  - type: Mall
    if: { any: [{ all: [{ on_side_story: false }, { divisor: 3 }] }, { not: { weekdays: [Sun] } }] }",
    ];
    assert_accepted::<TaskFile>(files, true, true);
}

#[test]
fn cli_config_files() {
    let example: Value = toml::from_str(include_str!("../../../examples/cli.toml")).unwrap();
    let valid = [
        &example.to_string(),
        "resource: { source: { type: git }, backend: null }",
        "{}",
        "$schema: ./cli.schema.json\ngithub_proxy: https://proxy.example.com/\nextra_top: 1",
        "core: { channel: Stable }\ncli: { channel: Nightly }",
        "core: { channel: stable, test_time: 0 }\ncli: { channel: alpha }",
        "core: { channel: Alpha, api_url: 'https://api.example.com' }\ncli: { channel: Beta }",
        "resource: { source: { type: mirrorchyan, cdk: true } }",
        "resource: { source: { type: mirrorchyan, cdk: false } }",
        "resource: { source: { type: mirrorchyan, cdk: 'my-token' } }",
        "resource: { source: { type: mirrorchyan, cdk: { env: MAA_TOKEN } } }",
        "resource: { source: { type: mirrorchyan, cdk: { cmd: [pass, show] } } }",
        "resource: { backend: libgit2, remote: { branch: main, passphrase: { env: SSH_PASS } } }",
        "resource: { backend: git }",
        "resource: { source: { type: git, backend: libgit2, branch: main, use_ssh_agent: true } }",
        "hot_update: { api_url: 'https://api.example.com', check_interval: 0 }",
    ];
    assert_accepted::<CLIConfig>(valid, true, true);

    let secret = |cdk: &str| format!("resource: {{ source: {{ type: mirrorchyan, cdk: {cdk} }} }}");
    let invalid = [
        secret("{}"),
        secret("{ cmd: [pass], env: TOKEN }"),
        secret("{ foo: bar }"),
        secret("{ env: TOKEN, extra: 1 }"),
        secret("{ env: 1 }"),
    ]
    .into_iter()
    .chain(
        [
            "resource: { backend: git, source: { type: git } }",
            "resource:\n  remote: { branch: main }\n  source: { type: git }",
            "resource: { unknown: 1 }",
            "core: { channel: nightly }",
            "cli: { channel: unknown }",
            "resource: { source: { type: mirrorchyan } }",
            "github_proxy: 1",
        ]
        .map(str::to_owned),
    );
    assert_accepted::<CLIConfig>(invalid, false, false);
}

#[test]
fn invalid_task_files() {
    let files = [
        "tasks: [{ type: Mall }]",
        "version: 1\ntasks: [{ type: Mall }]",
        "version: 2",
        "version: 2\ntasks: null",
        "version: 2\nsessions: [{ account: a, tasks: null }]",
        "version: 2\ntasks: [{ type: null }]",
        "version: 2\ntasks: []",
        "version: 2\nsessions: []",
        "version: 2\nsessions: [{ account: a }]",
        "version: 2\ntasks: [{ type: Mall }]\nsessions: [{}]",
        "version: 2\ntasks: [{ type: Mall }]\nsessions: [{ account: '' }]",
        "version: 2\ntasks: [{ type: Mall }]\nsessions: [{ account: a, set: { b: [1] } }]",
        "version: 2\ntasks: [{ type: Mall }]\nunknown: 1",
        "version: 2\ntasks: [{}]",
        "version: 2\ntasks: [{ type: Unknown }]",
        "version: 2\ntasks: [{ type: fight }]",
        "version: 2\ntasks: [{ type: FIGHT }]",
        "version: 2\ntasks: [{ type: StartUp }]",
        "version: 2\ntasks: [{ type: CloseDown }]",
    ];
    assert_accepted::<TaskFile>(files, false, false);

    let fields = [
        "unknown: 1",
        "override_strategy: last",
        "overrides: []",
        "overrides: [{ params: {} }]",
        "overrides: [{ if: { on_side_story: true } }]",
        "overrides: [{ if: { on_side_story: true }, inputs: { times: { default: 1 } } }]",
        "overrides: [{ if: { on_side_story: true }, params: {}, inputs: {} }]",
        // Conditions
        "if: {}",
        "if: { unknown: 1 }",
        "if: { weekdays: [] }",
        "if: { weekdays: [Someday] }",
        "if: { weekdays: [Mon], on_side_story: true }",
        "if: { divisor: 0 }",
        "if: { remainder: 1 }",
        "if: { time_from: null }",
        "if: { date_until: null }",
        "if: { time_from: noon }",
        "if: { date_from: 2026-12-24 }",
        "if: { date_from: '2026-12-24T16:00:00+08:00' }",
        "if: { timezone: 8 }",
        "if: { on_side_story: true, timezone: 8 }",
        "if: { divisor: 2, timezone: 15 }",
        "if: { divisor: 2, timezone: UTC }",
        "if: { divisor: 2, timezone: Official }",
        "if: { all: [] }",
        "if: { any: [{}] }",
        "params: { client_type: null }",
        "params: { time: 1 }",
        "inputs: { time: { default: 1 } }",
        "overrides: [{ if: { weekdays: [Mon] }, params: { time: 1 } }]",
        // Inputs
        "inputs: { times: 1 }",
        "inputs: { enable: { type: bool } }",
        "inputs: { times: { type: null } }",
        "inputs: { times: { id: ' a' } }",
        "inputs: { enable: [] }",
        "inputs: { times: { default: [1] } }",
        "inputs: { enable: { id: '' } }",
        "inputs: { times: { default: a } }",
        "inputs: { times: { default: 1, unknown: 1 } }",
        "inputs: { times: { default: 1, default_index: 1 } }",
        "inputs: { times: { type: int, options: [1] } }",
        "inputs: { times: { options: [1, a] } }",
        "inputs: { times: { options: [1], default_index: 0 } }",
        "inputs: { times: { options: [] } }",
        "inputs: { times: { default: 1, id: a=b } }",
        "inputs: { stage: { options: [1-7], id: a=b } }",
    ];
    let files = fields.map(|fields| format!("version: 2\ntasks: [{{ type: Fight, {fields} }}]"));
    assert_accepted::<TaskFile>(files, false, false);
}

/// Rules that depend on several settings are not part of the schemas.
#[test]
fn task_files_that_only_the_parser_rejects() {
    let files = [
        "{ type: Mall, if: { divisor: 2, remainder: 2 } }",
        "{ type: Mall, if: { time_from: '25:00' } }",
        "{ type: Fight, inputs: { times: { options: [1], default_index: 2 } } }",
        "{ type: Fight, params: { times: 1 }, inputs: { times: { default: 1 } } }",
        "{ type: Mall, params: { enable: true }, inputs: { enable: {} } }",
    ]
    .map(|task| format!("version: 2\ntasks: [{task}]"));
    assert_accepted::<TaskFile>(files, true, false);

    let no_login = "version: 2\nstart_game: false\ntasks: [{ type: Mall }]";
    assert_accepted::<TaskFile>([no_login], true, true);
    let sessions = format!("{no_login}\nsessions: [{{ account: a }}]");
    assert_accepted::<TaskFile>([sessions], true, false);
}

#[test]
fn types_of_parameters() {
    let validator = Validator::new::<TaskFile>();
    let schema = generate::<TaskFile>();
    // Exercise every declared parameter, including its question and override paths.
    for variant in schema["definitions"]["Task"]["oneOf"].as_array().unwrap() {
        let task = &variant["properties"]["type"]["const"];
        let reference = variant["properties"]["params"]["allOf"][0]["$ref"]
            .as_str()
            .unwrap();
        let params = schema.pointer(reference.trim_start_matches('#')).unwrap();
        for (name, field) in params["properties"].as_object().unwrap() {
            let field = field.pointer("/anyOf/0").unwrap_or(field);
            let field = match field["$ref"].as_str() {
                Some(reference) => schema.pointer(reference.trim_start_matches('#')).unwrap(),
                None => field,
            };
            let ty = field.pointer("/type/0").unwrap_or(&field["type"]);
            let (valid, invalid, has_answer) = match ty.as_str() {
                Some("boolean") => (json!(true), json!(1), true),
                Some("integer") => (json!(1), json!(1.5), true),
                Some("number") => (json!(0.5), json!("0.5"), true),
                Some("string") => (json!("a"), json!(1), true),
                Some("array") | None => (json!([]), json!({}), false),
                Some("object") => (json!({}), json!([]), false),
                _ => panic!("unexpected schema for {task}.{name}: {field}"),
            };
            let valid = field["enum"].get(0).cloned().unwrap_or(valid);
            for (key, value, accepts) in [
                ("params", Value::Null, true),
                ("inputs", Value::Null, has_answer),
                ("params", valid.clone(), true),
                ("params", invalid.clone(), false),
                ("inputs", json!({ "default": valid }), has_answer),
                ("inputs", json!({ "default": invalid }), false),
            ] {
                let block = json!({ key: { name: value } });
                let mut item = block.clone();
                item["if"] = json!({ "on_side_story": true });
                for (mut fields, expected) in [
                    (block, accepts),
                    (json!({ "overrides": [item] }), key == "params" && accepts),
                ] {
                    fields["type"] = task.clone();
                    let file = json!({ "version": 2, "tasks": [fields] });
                    assert_eq!(validator.accepts(&file), expected, "{file}");
                    let error = TaskFile::deserialize(&file).err();
                    assert_eq!(error.is_none(), expected, "{error:?}: {file}");
                }
            }
        }
    }
}

#[test]
fn parameter_constraints() {
    let files = |tasks: &[&str]| {
        tasks
            .iter()
            .map(|task| format!("version: 2\ntasks: [{{ {task} }}]"))
            .collect::<Vec<_>>()
    };
    assert_accepted::<TaskFile>(
        files(&[
            "type: Custom, params: { params: { nested: [1, true, null] } }",
            "type: SingleStep, params: { type: copilot, subtype: action, details: { key: 1 } }",
            "type: Fight, params: { series: -1, times: 0, drops: { ore: 1 } }",
            "type: Infrast, inputs: { threshold: { options: [0, 0.5, 1] } }",
            "type: Recruit, params: { select: [4, 5], confirm: [-1], recruitment_time: { '3': 60, '6': 540 } }",
            "type: Copilot, params: { copilot_list: [{ filename: a, nav_name_override: null }], formation_index: 4 }",
            "type: OperProgress, params: { plans: [{ name: A, role: sNiPeR, skill_mastery: [3, 0, 1] }] }",
            "type: Roguelike, params: { difficulty: -1, blackflow_start_rewards: 4095 }",
        ]),
        true,
        true,
    );
    assert_accepted::<TaskFile>(
        files(&[
            "type: Depot, params: { time: null }",
            "type: Copilot, params: { copilot_list: [{ filename: a, raid: true }] }",
            "type: Fight, params: { series: 11 }",
            "type: Fight, params: { times: 2147483648 }",
            "type: Fight, params: { drops: { ore: -1 } }",
            "type: Infrast, params: { threshold: 1.2 }",
            "type: Infrast, inputs: { threshold: { default: -0.1 } }",
            "type: Infrast, params: { facility: [Unknown] }",
            "type: Mall, params: { select_formation: 5 }",
            "type: Copilot, params: { formation_index: 5 }",
            "type: Copilot, inputs: { support_unit_usage: { options: [0, 4] } }",
            "type: Copilot, inputs: { loop_times: { default: -1 } }",
            "type: SSSCopilot, overrides: [{ if: { weekdays: [Tue] }, params: { loop_times: 0 } }]",
            "type: Recruit, params: { recruitment_time: { '3': 541 } }",
            "type: Recruit, params: { recruitment_time: { '2': 60 } }",
            "type: StrongholdProtocol, params: { target: 4 }",
            "type: Roguelike, params: { mode: 2 }",
            "type: Roguelike, params: { blackflow_start_rewards: 4096 }",
            "type: Roguelike, params: { core_char_list: [A] }",
            "type: OperProgress, params: { plans: [{ name: A, skill_mastery: [4, 0, 1] }] }",
            "type: ParadoxCopilot, params: { list: [a, { id: 2, filename: b }] }",
        ]),
        false,
        false,
    );
}
