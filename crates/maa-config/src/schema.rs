//! Generates the JSON Schemas in `crates/maa-cli/schemas/v2`, which let editors complete and check
//! profiles and task files.
//!
//! They accept every valid file that uses the documented spelling of names. Rules that depend on
//! several settings, such as whether a client supports reports, are only checked by maa-cli.

use std::{borrow::Cow, env, fs, path::Path};

use boon::{Compiler, SchemaIndex, Schemas};
use maa_types::{ClientType, TaskType, TouchMode};
use schemars::{
    JsonSchema, Schema, SchemaGenerator, generate::SchemaSettings, json_schema,
    transform::RecursiveTransform,
};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::{
    context::PROFILE_PARAMS,
    profile::{Profile, RawProfile},
    task::{
        RawTaskFile, TaskFile,
        params::{self, Kind, known},
    },
};

pub const TIME: &str = r"^\d{1,2}:\d{1,2}(:\d{1,2})?$";
pub const DATE: &str = r"^\d{4}-\d{1,2}-\d{1,2}T\d{1,2}:\d{1,2}(:\d{1,2})?$";

pub fn version(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "const": 2 })
}

pub fn client_type(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "enum": ClientType::NAMES })
}

pub fn adb_touch_mode(_: &mut SchemaGenerator) -> Schema {
    // The spelling used in the documentation instead of the one MaaCore expects.
    let names = ["ADB", "MiniTouch", "MaaTouch", "MaaFwAdb"];
    assert_eq!(names.len(), TouchMode::COUNT - 1, "all except MacPlayTools");
    json_schema!({ "enum": names })
}

pub fn task_type(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "enum": TaskType::NAMES })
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
            { "const": "Local" },
            { "type": "integer", "minimum": -12, "maximum": 14 },
        ],
    })
}

pub fn answers(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "type": "object", "additionalProperties": { "type": SCALAR } })
}

/// The top-level `tasks` can only be omitted if every session has its own.
pub fn require_tasks(schema: &mut Schema) {
    schema.insert(
        "anyOf".to_owned(),
        json!([
            { "required": ["tasks"] },
            {
                "required": ["sessions"],
                "properties": { "sessions": { "items": { "required": ["tasks"] } } },
            },
        ]),
    );
}

const SCALAR: [&str; 3] = ["string", "number", "boolean"];

/// The parameters of any task, see [`maa_task_params::ParamsTemplate`].
///
/// This also defines the schemas that [`params_by_task_type`] refers to.
pub fn params(generator: &mut SchemaGenerator) -> Schema {
    for task_type in TaskType::VARIANTS {
        let mut properties = Map::new();
        for (name, kind) in [("enable", Kind::Bool)].iter().chain(known(task_type)) {
            let schema = define_param_of(*kind, generator);
            properties.insert((*name).to_owned(), schema);
        }
        let schema = json!({ "properties": properties });
        generator
            .definitions_mut()
            .insert(params_name(task_type), schema);
    }

    let properties: Map<_, _> = PROFILE_PARAMS
        .iter()
        .map(|name| ((*name).to_owned(), json!(false)))
        .collect();
    json_schema!({
        "description": "Parameters of MaaCore, see https://docs.maa.plus/en-us/protocol/integration.html",
        "type": "object",
        "properties": properties,
        "additionalProperties": generator.subschema_for::<Param>(),
    })
}

fn params_name(task_type: TaskType) -> String {
    format!("{task_type}Params")
}

/// Returns a reference to the schema of a parameter of this kind.
fn define_param_of(kind: Kind, generator: &mut SchemaGenerator) -> Value {
    let input = generator.subschema_for::<InputObject>();
    let conditional = generator.subschema_for::<ConditionalParam>();
    let array_of = |item: Value| json!({ "type": "array", "items": { "anyOf": [item, input] } });
    let int = json!({ "type": "integer" });
    let string = json!({ "type": "string" });
    let (name, schema) = match kind {
        Kind::Bool => ("BoolParam", json!({ "type": "boolean" })),
        Kind::Int => ("IntParam", int),
        Kind::Number => ("NumberParam", json!({ "type": "number" })),
        Kind::String => ("StringParam", string),
        Kind::Ints => ("IntsParam", array_of(int)),
        Kind::Strings => ("StringsParam", array_of(string)),
        Kind::IntMap => (
            "IntMapParam",
            json!({
                "type": "object",
                "additionalProperties": { "anyOf": [int, input, conditional] },
            }),
        ),
        Kind::Array => ("ArrayParam", json!({ "type": "array" })),
        Kind::Object => ("ObjectParam", json!({ "type": "object" })),
    };
    let schema = json!({ "anyOf": [schema, input, conditional] });
    generator.definitions_mut().insert(name.to_owned(), schema);
    json!({ "$ref": format!("#/definitions/{name}") })
}

/// Restricts `params` and the `params` of `overrides` to those of the task type.
pub fn params_by_task_type(schema: &mut Schema) {
    let types: Vec<_> = TaskType::VARIANTS
        .iter()
        .map(|task_type| {
            let params = json!({ "$ref": format!("#/definitions/{}", params_name(*task_type)) });
            json!({
                "if": { "properties": { "type": { "const": task_type } } },
                "then": {
                    "properties": {
                        "params": params,
                        "overrides": { "items": { "properties": { "params": params } } },
                    },
                },
            })
        })
        .collect();
    schema.insert("allOf".to_owned(), types.into());
}

/// The value of a parameter.
struct Param;

impl JsonSchema for Param {
    fn schema_name() -> Cow<'static, str> {
        "Param".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "anyOf": [
                generator.subschema_for::<Template>(),
                generator.subschema_for::<ConditionalParam>(),
            ],
        })
    }
}

/// A value that may contain inputs.
struct Template;

impl JsonSchema for Template {
    fn schema_name() -> Cow<'static, str> {
        "Template".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "anyOf": [
                { "type": SCALAR },
                { "type": "array", "items": generator.subschema_for::<Self>() },
                generator.subschema_for::<InputObject>(),
                {
                    "type": "object",
                    "properties": { "input": false, "if": false },
                    "additionalProperties": generator.subschema_for::<Param>(),
                },
            ],
        })
    }
}

struct InputObject;

impl JsonSchema for InputObject {
    fn schema_name() -> Cow<'static, str> {
        "InputObject".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "properties": { "input": generator.subschema_for::<Input>() },
            "required": ["input"],
            "additionalProperties": false,
        })
    }
}

struct ConditionalParam;

impl JsonSchema for ConditionalParam {
    fn schema_name() -> Cow<'static, str> {
        "ConditionalParam".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "properties": {
                "if": {
                    "description": "Omit the parameter unless these parameters have these values",
                    "type": "object",
                    "minProperties": 1,
                    "additionalProperties": { "type": SCALAR },
                },
                "value": generator.subschema_for::<Template>(),
                "input": generator.subschema_for::<Input>(),
            },
            "required": ["if"],
            "oneOf": [{ "required": ["value"] }, { "required": ["input"] }],
            "additionalProperties": false,
        })
    }
}

struct Input;

impl JsonSchema for Input {
    fn schema_name() -> Cow<'static, str> {
        "Input".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "A question that is asked before the tasks are executed",
            "type": "object",
            "properties": {
                "id": {
                    "description": "The name for `--set` and the `set` of a session",
                    "type": "string",
                },
                "description": { "type": "string" },
                "type": {
                    "description": "Required without `default` and `options`",
                    "enum": ["bool", "int", "float", "string"],
                },
                "default": { "type": SCALAR },
                "options": {
                    "type": "array",
                    "minItems": 1,
                    "items": {
                        "anyOf": [
                            { "type": SCALAR },
                            {
                                "type": "object",
                                "properties": {
                                    "value": { "type": SCALAR },
                                    "description": { "type": "string" },
                                },
                                "required": ["value"],
                                "additionalProperties": false,
                            },
                        ],
                    },
                },
                "default_index": {
                    "description": "The position of the default in `options`, starting from 1",
                    "type": "integer",
                    "minimum": 1,
                },
                "allow_custom": {
                    "description": "Whether other values than the `options` are accepted",
                    "type": "boolean",
                },
            },
            "additionalProperties": false,
            "anyOf": [
                { "required": ["type"] },
                { "required": ["default"] },
                { "required": ["options"] },
            ],
            "not": { "required": ["default", "options"] },
            "dependencies": { "default_index": ["options"], "allow_custom": ["options"] },
        })
    }
}

/// An optional setting should be left out, so do not suggest `null` for it.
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
        variants.retain(|variant| variant != &json!({ "type": "null" }));
    }
    if schema.get("default") == Some(&Value::Null) {
        schema.remove("default");
    }
}

fn generate<T: JsonSchema>() -> Value {
    SchemaSettings::draft07()
        .with_transform(RecursiveTransform(forbid_null))
        .into_generator()
        .into_root_schema_for::<T>()
        .to_value()
}

#[test]
fn files_are_up_to_date() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../maa-cli/schemas/v2");
    for (name, schema) in [
        ("profile", generate::<RawProfile>()),
        ("task", generate::<RawTaskFile>()),
    ] {
        let path = dir.join(format!("{name}.schema.json"));
        if env::var_os("UPDATE_SCHEMAS").is_some() {
            let mut json = serde_json::to_string_pretty(&schema).unwrap();
            json.push('\n');
            fs::create_dir_all(&dir).unwrap();
            fs::write(&path, json).unwrap();
        }
        let file = fs::read_to_string(&path).unwrap_or_default();
        assert!(
            serde_json::from_str(&file).is_ok_and(|file: Value| file == schema),
            "{} is outdated, run `UPDATE_SCHEMAS=1 cargo test -p maa-config schema`",
            path.display()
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
        compiler
            .add_resource("schema.json", generate::<T>())
            .unwrap();
        let mut schemas = Schemas::new();
        let index = compiler.compile("schema.json", &mut schemas).unwrap();
        Self { schemas, index }
    }

    fn accepts(&self, file: &Value) -> bool {
        self.schemas.validate(file, self.index).is_ok()
    }
}

/// Checks whether the schema and the parser accept `files`, which are separated by `---`.
#[track_caller]
fn assert_accepted<T: JsonSchema, P: DeserializeOwned>(
    files: &str,
    by_schema: bool,
    by_parser: bool,
) {
    let validator = Validator::new::<T>();
    for file in files.split("---\n") {
        let value: Value = yaml_serde::from_str(file).unwrap();
        assert_eq!(validator.accepts(&value), by_schema, "schema:\n{file}");
        let parsed = serde_json::from_value::<P>(value);
        assert_eq!(parsed.is_ok(), by_parser, "{:?}:\n{file}", parsed.err());
    }
}

#[test]
fn valid_profiles() {
    assert_accepted::<RawProfile, Profile>(
        r#"
version: 2
connection: { type: ADB, touch_mode: ADB }
---
$schema: ./profile.schema.json
version: 2
client_type: txwy
account: "1234"
connection:
  type: ADB
  address: emulator-5554
  adb_path: adb
  touch_mode: MaaFwAdb
  adb_lite: true
  kill_adb_on_exit: false
  config: CompatMac
behavior: { auto_reconnect: false, deployment_with_pause: true }
advanced: { inference_engine: "webgpu:0", user_resource: true }
---
version: 2
connection: { type: Waydroid, lifecycle: managed }
report:
  penguin: { enable: true, id: "1" }
  yituliu: { enable: false }
---
version: 2
connection: { type: PlayCover, address: "127.0.0.1:1717", screencap_mode: SCK }
---
version: 2
connection: { type: MuMuPro, touch_mode: MiniTouch }
---
version: 2
connection: { type: Androws, touch_mode: MaaTouch }
"#,
        true,
        true,
    );
}

#[test]
fn invalid_profiles() {
    assert_accepted::<RawProfile, Profile>(
        r#"
connection: { type: ADB }
---
version: 1
connection: { type: ADB }
---
version: 2
---
version: 2
connection: { address: emulator-5554 }
---
version: 2
connection: { type: ADB, lifecycle: auto }
---
version: 2
connection: { type: Waydroid, address: "127.0.0.1:5555" }
---
version: 2
connection: { type: PlayCover, adb_path: adb }
---
version: 2
connection: { type: ADB, touch_mode: MacPlayTools }
---
version: 2
connection: { type: ADB }
account: " "
---
version: 2
connection: { type: ADB }
account: 1234
---
version: 2
connection: { type: ADB }
client_type: Global
---
version: 2
connection: { type: ADB }
report: { penguin: { id: "1" } }
---
version: 2
connection: { type: ADB }
advanced: { inference_engine: "" }
---
version: 2
connection: { type: ADB }
unknown: true
"#,
        false,
        false,
    );
}

#[test]
fn valid_task_files() {
    assert_accepted::<RawTaskFile, TaskFile>(
        r#"
version: 2
tasks: [{ type: Award }]
---
$schema: ./task.schema.json
version: 2
start_game: false
close_game: true
tasks:
  - type: StartUp
  - name: daily
    type: Fight
    if: { weekdays: [Mon, Tuesday] }
    params:
      enable: { input: { type: bool } }
      stage: { input: { id: stage, options: [1-7, { value: CE-6, description: LMD }], default_index: 2 } }
      medicine: { if: { stage: CE-6 }, input: { default: 1, description: How many } }
      stone: { if: { stage: CE-6 }, value: 0 }
      drops: { "30011": 10, "30012": { input: { type: int } } }
      new_parameter: [{ nested: [1, 2.5, { input: { default: a } }] }]
    overrides:
      - if: { on_side_story: true }
        params: { stage: "" }
    override_strategy: merge
  - type: Recruit
    params: { select: [4, { input: { default: 5 } }], recruitment_time: { "3": 540 } }
sessions:
  - account: "1234"
    set: { stage: CE-6, count: 1, flag: true }
  - account: "5678"
    tasks: [{ type: Mall }]
---
version: 2
sessions: [{ account: "1234", tasks: [{ type: Mall }] }]
---
version: 2
tasks:
  - { type: Mall, if: { divisor: 2, remainder: 1, timezone: Local } }
  - { type: Mall, if: { time_from: "4:00", timezone: -12 } }
  - { type: Mall, if: { time_from: "16:00:00", time_until: "04:00" } }
  - { type: Mall, if: { date_until: "2026-12-24T16:00:00", timezone: 14 } }
  - { type: Mall, if: { date_from: "2026-12-24T16:00" } }
  - type: Mall
    if:
      any:
        - all: [{ on_side_story: false }, { divisor: 3 }]
        - not: { weekdays: [Sun] }
"#,
        true,
        true,
    );
}

#[test]
fn invalid_task_files() {
    let tasks = [
        "{}",
        "{ type: Unknown }",
        "{ type: Mall, unknown: 1 }",
        "{ type: Mall, overrides: [] }",
        "{ type: Mall, overrides: [{ params: {} }] }",
        "{ type: Mall, overrides: [{ if: { on_side_story: true } }] }",
        "{ type: Mall, override_strategy: last }",
        // Conditions
        "{ type: Mall, if: {} }",
        "{ type: Mall, if: { unknown: 1 } }",
        "{ type: Mall, if: { weekdays: [] } }",
        "{ type: Mall, if: { weekdays: [Someday] } }",
        "{ type: Mall, if: { weekdays: [Mon], on_side_story: true } }",
        "{ type: Mall, if: { divisor: 0 } }",
        "{ type: Mall, if: { remainder: 1 } }",
        "{ type: Mall, if: { time_from: noon } }",
        "{ type: Mall, if: { date_from: 2026-12-24 } }",
        "{ type: Mall, if: { date_from: \"2026-12-24T16:00:00+08:00\" } }",
        "{ type: Mall, if: { timezone: 8 } }",
        "{ type: Mall, if: { on_side_story: true, timezone: 8 } }",
        "{ type: Mall, if: { divisor: 2, timezone: 15 } }",
        "{ type: Mall, if: { divisor: 2, timezone: UTC } }",
        "{ type: Mall, if: { all: [] } }",
        "{ type: Mall, if: { any: [{}] } }",
        // Parameters
        "{ type: Mall, params: [] }",
        "{ type: Mall, params: { a: null } }",
        "{ type: Mall, params: { a: { input: { type: bool }, value: 1 } } }",
        "{ type: Mall, params: { a: { if: { b: 1 } } } }",
        "{ type: Mall, params: { a: { if: {}, value: 1 } } }",
        "{ type: Mall, params: { a: { if: { b: [1] }, value: 1 } } }",
        "{ type: Mall, params: { a: { if: { b: 1 }, value: 1, input: { default: 1 } } } }",
        "{ type: Mall, params: { a: [{ if: { b: 1 }, value: 1 }] } }",
        "{ type: Mall, params: { a: { input: {} } } }",
        "{ type: Mall, params: { a: { input: { type: text } } } }",
        "{ type: Mall, params: { a: { input: { default: 1, unknown: 1 } } } }",
        "{ type: Mall, params: { a: { input: { default: 1, options: [1] } } } }",
        "{ type: Mall, params: { a: { input: { default: 1, default_index: 1 } } } }",
        "{ type: Mall, params: { a: { input: { default: 1, allow_custom: true } } } }",
        "{ type: Mall, params: { a: { input: { options: [] } } } }",
        "{ type: Mall, params: { a: { input: { options: [1], default_index: 0 } } } }",
        "{ type: Mall, params: { a: { input: { options: [{ description: a }] } } } }",
    ];
    let tasks = tasks.map(|task| format!("version: 2\ntasks: [{task}]\n"));
    let files = [
        "tasks: [{ type: Mall }]\n",
        "version: 1\ntasks: [{ type: Mall }]\n",
        "version: 2\n",
        "version: 2\ntasks: []\n",
        "version: 2\nsessions: []\n",
        "version: 2\nsessions: [{ account: a }]\n",
        "version: 2\ntasks: [{ type: Mall }]\nsessions: [{}]\n",
        "version: 2\ntasks: [{ type: Mall }]\nsessions: [{ account: 1 }]\n",
        "version: 2\ntasks: [{ type: Mall }]\nsessions: [{ account: a, set: { b: [1] } }]\n",
        "version: 2\ntasks: [{ type: Mall }]\nunknown: 1\n",
    ];
    let files: Vec<_> = files.into_iter().map(str::to_owned).chain(tasks).collect();
    assert_accepted::<RawTaskFile, TaskFile>(&files.join("---\n"), false, false);

    let reserved = PROFILE_PARAMS
        .map(|name| format!("version: 2\ntasks: [{{ type: Fight, params: {{ {name}: a }} }}]\n"));
    assert_accepted::<RawTaskFile, TaskFile>(&reserved.join("---\n"), false, false);
}

/// Rules that depend on several settings are not part of the schemas.
#[test]
fn files_that_only_the_parser_rejects() {
    assert_accepted::<RawProfile, Profile>(
        r#"
version: 2
client_type: YoStarEN
account: "1234"
connection: { type: ADB }
---
version: 2
client_type: txwy
connection: { type: ADB }
report: { penguin: { enable: true } }
"#,
        true,
        false,
    );
    assert_accepted::<RawTaskFile, TaskFile>(
        r#"
version: 2
tasks: [{ type: StartUp }]
---
version: 2
close_game: true
tasks: [{ type: CloseDown }]
---
version: 2
tasks: [{ type: Mall, if: { divisor: 2, remainder: 2 } }]
---
version: 2
tasks: [{ type: Mall, if: { time_from: "25:00" } }]
---
version: 2
tasks: [{ type: Mall, params: { a: { input: { options: [1, a] } } } }]
---
version: 2
tasks: [{ type: Mall, params: { a: { input: { options: [1], default_index: 2 } } } }]
"#,
        true,
        false,
    );
}

/// The types of parameters are checked when a task file is evaluated, not when it is parsed.
#[test]
fn types_of_parameters() {
    let validator = Validator::new::<RawTaskFile>();
    for task_type in TaskType::VARIANTS {
        for (name, kind) in [("enable", Kind::Bool)].iter().chain(known(task_type)) {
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
            for (value, is_valid) in [(valid, true), (invalid, false)] {
                let params = Map::from_iter([((*name).to_owned(), value)]);
                assert_eq!(params::check(task_type, &params).is_ok(), is_valid);
                let condition = json!({ "on_side_story": true });
                for task in [
                    json!({ "type": task_type, "params": params }),
                    json!({
                        "type": task_type,
                        "overrides": [{ "if": condition, "params": params }],
                    }),
                ] {
                    let file = json!({ "version": 2, "start_game": false, "tasks": [task] });
                    assert_eq!(validator.accepts(&file), is_valid, "{file}");
                }
            }
        }
    }
}
