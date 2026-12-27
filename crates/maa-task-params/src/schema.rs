use std::{borrow::Cow, marker::PhantomData};

use maa_question::{Confirm, Inquiry, Select};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde_json::{Map, Number, Value, json};

use crate::{InputFields, InputSpec, InputType, field::Field};

/// A section of a task template whose properties depend on the task type.
#[derive(Clone, Copy, Debug)]
pub enum Block {
    Params,
    Inputs,
    ChangedInputs,
}

impl Block {
    pub(crate) fn properties<P: JsonSchema, I: JsonSchema, C: JsonSchema>(
        self,
        fields: &[Field],
        generator: &mut SchemaGenerator,
    ) -> Schema {
        // The caller supplies the common rules for unknown and reserved properties.
        let mut schema = match self {
            Self::Params => P::json_schema(generator),
            Self::Inputs => I::json_schema(generator),
            Self::ChangedInputs => C::json_schema(generator),
        };
        let mut properties = schema.remove("properties").unwrap_or_else(|| json!({}));
        if !matches!(self, Self::Params) {
            for field in fields.iter().filter(|field| !field.input) {
                properties[field.name] = Value::Bool(false);
            }
        }
        json_schema!({ "properties": properties })
    }

    /// Returns the schema for a property unknown to this version of maa-cli.
    pub fn additional_schema(self, generator: &mut SchemaGenerator) -> Schema {
        match self {
            Self::Params => {
                json_schema!({ "type": ["string", "number", "boolean", "array", "object"] })
            }
            Self::Inputs => additional_inputs::<false>(generator),
            Self::ChangedInputs => additional_inputs::<true>(generator),
        }
    }
}

fn additional_inputs<const CHANGE: bool>(generator: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "anyOf": [
            generator.subschema_for::<InputFields<bool, CHANGE>>(),
            generator.subschema_for::<InputFields<Number, CHANGE>>(),
            generator.subschema_for::<InputFields<String, CHANGE>>(),
        ],
    })
}

// A required, non-nullable field is inlined by schemars. Give its reusable question
// definition a separate type so all fields of the same kind reference it.
struct QuestionSchema<T, const CHANGE: bool>(PhantomData<T>);

impl<T: InputSpec, const CHANGE: bool> JsonSchema for InputFields<T, CHANGE> {
    fn schema_name() -> Cow<'static, str> {
        format!("{}Field", QuestionSchema::<T, CHANGE>::schema_name()).into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        generator.subschema_for::<QuestionSchema<T, CHANGE>>()
    }
}

impl<T: InputSpec, const CHANGE: bool> JsonSchema for QuestionSchema<T, CHANGE> {
    fn schema_name() -> Cow<'static, str> {
        let suffix = if CHANGE { "ChangedInputs" } else { "Inputs" };
        format!("{:?}{suffix}", T::KIND).into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let form = if CHANGE {
            Form::Change
        } else {
            Form::Declaration
        };
        match T::KIND.answers() {
            [answer] => answer.schema(form, generator),
            answers => {
                let schemas: Vec<_> = answers
                    .iter()
                    .map(|answer| answer.schema(form, generator))
                    .collect();
                json_schema!({ "anyOf": schemas })
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Form {
    Declaration,
    Change,
}

impl InputType {
    /// Returns the schema of an input of a task.
    pub fn declaration_schema(self, generator: &mut SchemaGenerator) -> Schema {
        self.schema(Form::Declaration, generator)
    }

    /// Returns the schema of the fields that an override changes, all of which are optional.
    pub fn change_schema(self, generator: &mut SchemaGenerator) -> Schema {
        self.schema(Form::Change, generator)
    }

    fn schema(self, form: Form, generator: &mut SchemaGenerator) -> Schema {
        match self {
            Self::Bool => question::<Confirm>("bool", form, generator),
            Self::Int => ask::<i64>("int", form, generator),
            Self::Float => ask::<Number>("float", form, generator),
            Self::String => ask::<String>("string", form, generator),
        }
    }
}

fn ask<T: JsonSchema>(name: &str, form: Form, generator: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "anyOf": [
            question::<Inquiry<T>>(name, form, generator),
            question::<Select<T>>(name, form, generator),
        ],
    })
}

/// Turns the schema of a question into that of an input.
fn question<Q: JsonSchema>(name: &str, form: Form, generator: &mut SchemaGenerator) -> Schema {
    let mut schema = Q::json_schema(generator);
    let object = schema.ensure_object();
    object.remove("description");

    let properties = &mut object["properties"];
    for property in properties
        .as_object_mut()
        .into_iter()
        .flat_map(Map::values_mut)
    {
        // Optional fields can be left out, but not be null.
        if let Some(types) = property.get_mut("type").and_then(Value::as_array_mut) {
            types.retain(|name| name != "null");
        }
    }
    properties["id"]["description"] = "The name for answers given in advance".into();
    properties["id"]["pattern"] = r"^[^=\s]([^=]*[^=\s])?$".into();
    properties["type"] = json!({
        "description": "Can be omitted if `default` or `options` tells the type",
        "const": name,
    });

    match form {
        Form::Change => {
            object.remove("required");
        }
        // The options are required and tell the type.
        Form::Declaration if object.contains_key("required") => {}
        Form::Declaration => {
            object.insert(
                "anyOf".to_owned(),
                json!([{ "required": ["type"] }, { "required": ["default"] }]),
            );
        }
    }
    schema
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn declarations_need_a_type_or_a_value_that_tells_it() {
        let generator = &mut SchemaGenerator::default();
        let schema = InputType::Int.declaration_schema(generator).to_value();
        let [inquiry, select] = &schema["anyOf"].as_array().unwrap()[..] else {
            panic!("an input is an inquiry or a selection: {schema}");
        };
        assert_eq!(
            inquiry["anyOf"],
            json!([{ "required": ["type"] }, { "required": ["default"] }])
        );
        assert_eq!(select["required"], json!(["options"]));
        for schema in [inquiry, select] {
            assert_eq!(schema["properties"]["type"]["const"], "int");
            assert_eq!(schema["additionalProperties"], false);
        }
        assert_eq!(inquiry["properties"]["default"]["type"], json!(["integer"]));
    }

    #[test]
    fn changes_require_nothing() {
        let generator = &mut SchemaGenerator::default();
        let schema = InputType::String.change_schema(generator).to_value();
        for schema in schema["anyOf"].as_array().unwrap() {
            assert_eq!(schema.get("required"), None);
            assert_eq!(schema.get("anyOf"), None);
        }
    }
}
