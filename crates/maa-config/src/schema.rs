//! Editor schemas for `cli.toml`, version 2 profiles and task files.
//!
//! They are generated from the types that parse the files. Rules that depend on several settings,
//! such as which clients support reports, are only checked by the parser.

#[cfg(test)]
use boon::{Compiler, SchemaIndex, Schemas};
#[cfg(test)]
use maa_task_params::{Kind, known};
use maa_types::ClientType;
#[cfg(test)]
use maa_types::TaskType;
use schemars::{
    JsonSchema, Schema, SchemaGenerator, generate::SchemaSettings, json_schema,
    transform::RecursiveTransform,
};
#[cfg(test)]
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

#[cfg(test)]
use crate::PROFILE_PARAMS;
use crate::{cli::CLIConfig, profile::Profile, task::TaskFile};

pub const TIME: &str = r"^\d{1,2}:\d{1,2}(:\d{1,2})?$";
pub const DATE: &str = r"^\d{4}-\d{1,2}-\d{1,2}T\d{1,2}:\d{1,2}(:\d{1,2})?$";

pub fn version(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "const": 2 })
}

pub fn client_type(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "enum": ClientType::VARIANTS })
}

#[cfg(test)]
fn task_types() -> impl Iterator<Item = TaskType> {
    let is_supported = |kind: &TaskType| !matches!(kind, TaskType::StartUp | TaskType::CloseDown);
    TaskType::VARIANTS.into_iter().filter(is_supported)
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

pub fn timezone(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "anyOf": [
            { "enum": ["Local", "Game"] },
            { "type": "integer", "minimum": -12, "maximum": 14 },
        ],
    })
}

pub fn answers(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "object",
        "additionalProperties": { "type": ["string", "number", "boolean"] },
    })
}

/// Returns a schema for each field, which accepts the objects that have it.
fn required(fields: &[&str]) -> Vec<Value> {
    let schemas = fields.iter().map(|field| json!({ "required": [field] }));
    schemas.collect()
}

pub fn single_condition(schema: &mut Schema) {
    let conditions = [
        &["weekdays"][..],
        &["divisor"],
        &["time_from", "time_until"],
        &["date_from", "date_until"],
        &["on_side_story"],
        &["all"],
        &["any"],
        &["not"],
    ];
    let any_of = |fields: &[&str]| json!({ "anyOf": required(fields) });
    let timed = any_of(&conditions[..4].concat());
    let dependencies = json!({ "remainder": ["divisor"], "timezone": timed });
    schema.insert("oneOf".to_owned(), conditions.map(any_of).to_vec().into());
    schema.insert("dependencies".to_owned(), dependencies);
}

/// The top-level `tasks` can only be omitted if every session has its own.
pub fn require_tasks(schema: &mut Schema) {
    let sessions = json!({
        "required": ["sessions"],
        "properties": { "sessions": { "items": { "required": ["tasks"] } } },
    });
    let variants = json!([{ "required": ["tasks"] }, sessions]);
    schema.insert("anyOf".to_owned(), variants);
}

pub fn require_changes(schema: &mut Schema) {
    schema.insert("anyOf".to_owned(), required(&["params", "inputs"]).into());
}

/// `resource.source` cannot be combined with the legacy `backend` or `remote` settings.
pub fn single_resource_source(schema: &mut Schema) {
    let conflicts = json!({
        "anyOf": [{ "required": ["source", "backend"] }, { "required": ["source", "remote"] }],
    });
    schema.insert("not".to_owned(), conflicts);
}

/// An optional setting should be left out instead of being `null`.
fn forbid_null(schema: &mut Schema) {
    let Some(schema) = schema.as_object_mut() else {
        return;
    };
    if let Some(Value::Array(types)) = schema.get_mut("type") {
        types.retain(|name| name != "null");
        if let [name] = &types[..] {
            let name = name.clone();
            schema.insert("type".to_owned(), name);
        }
    }
    if let Some(Value::Array(variants)) = schema.get_mut("anyOf") {
        variants.retain(|variant| *variant != json!({ "type": "null" }));
    }
    if schema.get("default") == Some(&Value::Null) {
        schema.remove("default");
    }
}

fn generate<T: JsonSchema>() -> Value {
    let settings = SchemaSettings::draft07().with_transform(RecursiveTransform(forbid_null));
    let schema = settings.into_generator().into_root_schema_for::<T>();
    schema.to_value()
}

/// Generates the JSON Schemas and their paths relative to the schema directory.
pub fn schemas() -> [(&'static str, Value); 3] {
    [
        ("cli.schema.json", generate::<CLIConfig>()),
        ("v2/profile.schema.json", generate::<Profile>()),
        ("v2/task.schema.json", generate::<TaskFile>()),
    ]
}

#[test]
fn files_are_up_to_date() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas");
    for (name, schema) in schemas() {
        let file = std::fs::read(dir.join(name)).unwrap_or_default();
        assert!(
            serde_json::from_slice(&file).is_ok_and(|file: Value| file == schema),
            "{name} is outdated, run `cargo x schema`",
        );
    }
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
      new_parameter: [{ nested: [1, 2.5, true] }]
    inputs:
      enable: { type: bool }
      stage: { id: stage, options: [1-7, { value: CE-6, description: LMD }], default_index: 2 }
      medicine: { default: 1, description: How many }
      new_input: { type: float, options: [1, 2.5], allow_custom: true }
    overrides:
      - if: { on_side_story: true }
        params: { stage: '' }
      - if: { weekdays: [Sat] }
        inputs:
          stage: { default_index: 1 }
          medicine: { default: 5 }
          times: { type: int }
      - if: { weekdays: [Sun] }
        params: { medicine: 0 }
        inputs: { stone: { default: 0 } }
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
        "version: 2\ntasks: []",
        "version: 2\nsessions: []",
        "version: 2\nsessions: [{ account: a }]",
        "version: 2\ntasks: [{ type: Mall }]\nsessions: [{}]",
        "version: 2\ntasks: [{ type: Mall }]\nsessions: [{ account: '' }]",
        "version: 2\ntasks: [{ type: Mall }]\nsessions: [{ account: a, set: { b: [1] } }]",
        "version: 2\ntasks: [{ type: Mall }]\nunknown: 1",
        "version: 2\ntasks: [{}]",
        "version: 2\ntasks: [{ type: Unknown }]",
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
        "overrides: [{ if: { on_side_story: true }, inputs: { a: 1 } }]",
        // Conditions
        "if: {}",
        "if: { unknown: 1 }",
        "if: { weekdays: [] }",
        "if: { weekdays: [Someday] }",
        "if: { weekdays: [Mon], on_side_story: true }",
        "if: { divisor: 0 }",
        "if: { remainder: 1 }",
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
        // Inputs
        "inputs: { a: 1 }",
        "inputs: { a: {} }",
        "inputs: { a: { default: [1] } }",
        "inputs: { a: { type: text } }",
        "inputs: { a: { type: int, default: a } }",
        "inputs: { a: { default: 1, unknown: 1 } }",
        "inputs: { a: { default: 1, default_index: 1 } }",
        "inputs: { a: { type: bool, options: [1] } }",
        "inputs: { a: { options: [1, a] } }",
        "inputs: { a: { options: [1], default_index: 0 } }",
        "inputs: { a: { options: [] } }",
        "inputs: { a: { default: 1, id: a=b } }",
    ];
    let reserved = PROFILE_PARAMS.iter().flat_map(|name| {
        ["params: { NAME: a }", "inputs: { NAME: { type: bool } }"]
            .map(|block| block.replace("NAME", name))
    });
    let fields = fields.map(str::to_owned).into_iter().chain(reserved);
    let files = fields.map(|fields| format!("version: 2\ntasks: [{{ type: Mall, {fields} }}]"));
    assert_accepted::<TaskFile>(files, false, false);
}

/// Rules that depend on several settings are not part of the schemas.
#[test]
fn task_files_that_only_the_parser_rejects() {
    let files = [
        "{ type: Mall, if: { divisor: 2, remainder: 2 } }",
        "{ type: Mall, if: { time_from: '25:00' } }",
        "{ type: Mall, inputs: { a: { options: [1], default_index: 2 } } }",
        "{ type: Mall, params: { a: 1 }, inputs: { a: { default: 1 } } }",
        "{ type: Mall, overrides: [{ if: { on_side_story: true }, inputs: { a: {} } }] }",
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
    for (task, name, kind) in
        task_types().flat_map(|task| known(task).map(move |(name, kind)| (task, name, kind)))
    {
        let (valid, invalid) = match kind {
            Kind::Bool => (json!(true), json!(1)),
            Kind::Int => (json!(-1), json!(1.5)),
            Kind::Number => (json!(0.5), json!("0.5")),
            Kind::String => (json!("a"), json!(1)),
            Kind::Ints => (json!([1, 2]), json!(["1"])),
            Kind::Strings => (json!(["a"]), json!("a")),
            Kind::IntMap => (json!({ "a": 1 }), json!({ "a": "1" })),
            Kind::Array => (json!([{ "a": 1 }, "b"]), json!({})),
            Kind::Object => (json!({ "a": [1] }), json!([])),
        };
        let has_answer = !kind.answers().is_empty();
        for (block, value, is_valid) in [
            ("params", valid.clone(), true),
            ("params", invalid.clone(), false),
            ("inputs", json!({ "default": valid }), has_answer),
            ("inputs", json!({ "default": invalid }), false),
        ] {
            let block = json!({ block: { name: value } });
            let mut item = block.clone();
            item["if"] = json!({ "on_side_story": true });
            for mut fields in [block, json!({ "overrides": [item] })] {
                fields["type"] = json!(task);
                let file = json!({ "version": 2, "tasks": [fields] });
                assert_eq!(validator.accepts(&file), is_valid, "{file}");
                let error = TaskFile::deserialize(&file).err();
                assert_eq!(error.is_none(), is_valid, "{error:?}: {file}");
            }
        }
    }
}
