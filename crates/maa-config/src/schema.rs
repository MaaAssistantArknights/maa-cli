//! The JSON Schemas in `crates/maa-cli/schemas/v2`, which let editors complete and check profiles
//! and task files.
//!
//! They are generated from the types that parse the files. Rules that depend on several settings,
//! such as which clients support reports, are only checked by the parser.

use std::{env, fs, path::Path};

use boon::{Compiler, SchemaIndex, Schemas};
use maa_task_params::InputType;
use maa_types::{ClientType, TaskType};
use schemars::{
    JsonSchema, Schema, SchemaGenerator, generate::SchemaSettings, json_schema,
    transform::RecursiveTransform,
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};

use crate::{
    PROFILE_PARAMS,
    profile::Profile,
    task::{
        TaskFile,
        params::{Kind, known},
    },
};

pub const TIME: &str = r"^\d{1,2}:\d{1,2}(:\d{1,2})?$";
pub const DATE: &str = r"^\d{4}-\d{1,2}-\d{1,2}T\d{1,2}:\d{1,2}(:\d{1,2})?$";

pub fn version(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "const": 2 })
}

pub fn client_type(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "enum": ClientType::VARIANTS })
}

pub fn touch_mode(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "enum": ["ADB", "MiniTouch", "MaaTouch", "MaaFwAdb"] })
}

/// Returns the default as it is spelled in the schema, which is not how MaaCore spells it.
pub fn default_touch_mode() -> &'static str {
    "MaaTouch"
}

pub fn task_type(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "enum": task_types().collect::<Vec<_>>() })
}

/// Returns the types of tasks that a task file can contain.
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
        "anyOf": [{ "const": "Local" }, { "type": "integer", "minimum": -12, "maximum": 14 }],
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

/// The objects of a task whose fields are parameters.
#[derive(Clone, Copy, Debug)]
enum Block {
    Params,
    Inputs,
    /// The `inputs` of an override.
    ChangedInputs,
}

pub fn params(generator: &mut SchemaGenerator) -> Schema {
    Block::Params.schema(generator)
}

pub fn inputs(generator: &mut SchemaGenerator) -> Schema {
    Block::Inputs.schema(generator)
}

pub fn changed_inputs(generator: &mut SchemaGenerator) -> Schema {
    Block::ChangedInputs.schema(generator)
}

/// Restricts the parameters of a task and its overrides to those of its type.
pub fn params_by_task_type(schema: &mut Schema) {
    let types = task_types().map(|kind| {
        let of_kind = |block: Block| json!({ "$ref": format!("#/definitions/{kind}{block:?}") });
        let changes = json!({
            "params": of_kind(Block::Params),
            "inputs": of_kind(Block::ChangedInputs),
        });
        json!({
            "if": { "properties": { "type": { "const": kind } }, "required": ["type"] },
            "then": {
                "properties": {
                    "params": of_kind(Block::Params),
                    "inputs": of_kind(Block::Inputs),
                    "overrides": { "items": { "properties": changes } },
                },
            },
        })
    });
    schema.insert("allOf".to_owned(), types.collect::<Vec<_>>().into());
}

impl Block {
    /// Returns the schema for all types of tasks.
    ///
    /// This also defines the schemas that [`params_by_task_type`] refers to.
    fn schema(self, generator: &mut SchemaGenerator) -> Schema {
        for kind in task_types() {
            let properties: Map<_, _> = known(kind)
                .map(|(name, kind)| (name.to_owned(), self.param(Some(kind), generator)))
                .collect();
            let definitions = generator.definitions_mut();
            definitions.insert(
                format!("{kind}{self:?}"),
                json!({ "properties": properties }),
            );
        }
        let reserved = PROFILE_PARAMS.map(|name| (name.to_owned(), json!(false)));
        json_schema!({
            "type": "object",
            "properties": Map::from_iter(reserved),
            "additionalProperties": self.param(None, generator),
        })
    }

    /// Returns the schema of a parameter, whose type is not always known.
    fn param(self, kind: Option<Kind>, generator: &mut SchemaGenerator) -> Value {
        let schema_of = match self {
            Self::Params => return kind.map_or_else(any_value, value),
            Self::Inputs => InputType::declaration_schema,
            Self::ChangedInputs => InputType::change_schema,
        };
        const ALL: &[InputType] = &[
            InputType::Bool,
            InputType::Int,
            InputType::Float,
            InputType::String,
        ];
        let types = kind.map_or(ALL, Kind::answers);
        let mut references = Vec::new();
        for answer in types {
            let name = format!("{answer:?}{self:?}");
            let schema = schema_of(*answer, generator).to_value();
            generator.definitions_mut().insert(name.clone(), schema);
            references.push(json!({ "$ref": format!("#/definitions/{name}") }));
        }
        match references.len() {
            0 => json!(false),
            1 => references.remove(0),
            _ => json!({ "anyOf": references }),
        }
    }
}

fn any_value() -> Value {
    json!({ "type": ["string", "number", "boolean", "array", "object"] })
}

fn value(kind: Kind) -> Value {
    match kind {
        Kind::Bool => json!({ "type": "boolean" }),
        Kind::Int => json!({ "type": "integer" }),
        Kind::Number => json!({ "type": "number" }),
        Kind::String => json!({ "type": "string" }),
        Kind::Ints => json!({ "type": "array", "items": value(Kind::Int) }),
        Kind::Strings => json!({ "type": "array", "items": value(Kind::String) }),
        Kind::IntMap => json!({ "type": "object", "additionalProperties": value(Kind::Int) }),
        Kind::Array => json!({ "type": "array" }),
        Kind::Object => json!({ "type": "object" }),
    }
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

#[test]
fn files_are_up_to_date() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../maa-cli/schemas/v2");
    for (name, schema) in [
        ("profile.schema.json", generate::<Profile>()),
        ("task.schema.json", generate::<TaskFile>()),
    ] {
        let path = dir.join(name);
        if env::var_os("UPDATE_SCHEMAS").is_some() {
            let json = serde_json::to_string_pretty(&schema).unwrap();
            fs::create_dir_all(&dir).unwrap();
            fs::write(&path, json + "\n").unwrap();
        }
        let file = fs::read_to_string(&path).unwrap_or_default();
        assert!(
            serde_json::from_str(&file).is_ok_and(|file: Value| file == schema),
            "{name} is outdated, run `UPDATE_SCHEMAS=1 cargo test -p maa-config schema`",
        );
    }
}

struct Validator {
    schemas: Schemas,
    index: SchemaIndex,
}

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
    let example = include_str!("../../maa-cli/config_examples/profiles/default.toml");
    let example: Value = toml::from_str(example).unwrap();
    let mut valid = profiles(&[
        "device: { type: ADB }",
        "device: { type: BlueStacks, path: ~/BlueStacks_nxt, config_path: ~/bluestacks.conf, instance: Pie64_2, lifecycle: keep }",
        "device: { type: AVD }",
        "device: { type: AVD, address: emulator-5554, sdk_path: ~/sdk, avd_name: demo, lifecycle: auto, window: true, gpu: auto, adb_lite: true, extras: ~/modavd }",
        "\
$schema: ./profile.schema.json
client_type: txwy
account: '1234'
device:
  type: ADB
  address: emulator-5554
  adb_path: adb
  touch_mode: MaaFwAdb
  adb_lite: true
  config: CompatMac
behavior: { auto_reconnect: never, deployment_with_pause: true }
advanced: { inference_engine: 'webgpu:0', user_resource: true }",
        "\
device: { type: Waydroid, touch_mode: ADB, lifecycle: keep }
report: { penguin: { enable: true, id: '1' }, yituliu: { enable: false } }",
        "device: { type: PlayCover, address: '127.0.0.1:1717', screencap_mode: SCK }",
        "device: { type: MuMuPro, touch_mode: MiniTouch }",
        "device: { type: Androws, touch_mode: MaaTouch }",
    ]);
    valid.push(example.to_string());
    assert_accepted::<Profile>(valid, true, true);

    let adb = "device: { type: ADB }";
    assert_accepted::<Profile>([adb, &format!("version: 1\n{adb}")], false, false);
    let mut invalid = profiles(&[
        "",
        "device: { address: emulator-5554 }",
        "device: { type: Emulator }",
        "device: { type: ADB, lifecycle: auto }",
        "device: { type: BlueStacks, path: ~/bs, config_path: ~/bluestacks.conf, instance: 'bad id' }",
        "device: { type: BlueStacks, path: ~/bs, instance: Pie64 }",
        "device: { type: ADB, extras: ~/modavd }",
        "device: { type: AVD, config: General }",
        "device: { type: AVD, adb_path: adb }",
        "device: { type: AVD, avd_name: '' }",
        "device: { type: AVD, touch_mode: MaaTouch }",
        "device: { type: ADB, touch_mode: Mouse }",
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
        "client_type: YoStarEN\naccount: '1234'\ndevice: { type: ADB }",
        "client_type: txwy\nreport: { penguin: { enable: true } }\ndevice: { type: ADB }",
    ]);
    assert_accepted::<Profile>(unsupported, true, false);

    let default = "version: 2\ndevice: { type: ADB }";
    let explicit = default.replace("ADB", &format!("ADB, touch_mode: {}", default_touch_mode()));
    let parse = |yaml: &str| yaml_serde::from_str::<Profile>(yaml).unwrap();
    assert_eq!(parse(default), parse(&explicit));
}

#[test]
fn valid_task_files() {
    let example = include_str!("../../maa-cli/config_examples/wpf/gui.new.toml");
    let example: Value = toml::from_str(example).unwrap();
    let files = [
        &example.to_string(),
        include_str!("../../maa-cli/config_examples/tasks/daily.yaml"),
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
