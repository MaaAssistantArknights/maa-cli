use serde::Deserialize;

use super::{Choice, CowStr, Select};

#[derive(Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(
    untagged,
    deny_unknown_fields,
    expecting = "an option must be a value of the same type, or an object with `value` and \
                 `description`"
)]
pub(super) enum RawChoice<T> {
    Plain(T),
    Described {
        value: T,
        description: Option<CowStr>,
    },
}

impl<T> From<RawChoice<T>> for Choice<T> {
    fn from(raw: RawChoice<T>) -> Self {
        match raw {
            RawChoice::Plain(value) => Self::new(value),
            RawChoice::Described { value, description } => Self { value, description },
        }
    }
}

#[derive(Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct RawSelect<T> {
    id: Option<CowStr>,
    description: Option<CowStr>,
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    options: Vec<Choice<T>>,
    /// The position of the default in `options`, starting from 1
    #[cfg_attr(feature = "schema", schemars(range(min = 1)))]
    default_index: Option<usize>,
    /// Whether values other than the `options` are accepted
    #[serde(default)]
    allow_custom: bool,
}

impl<T> TryFrom<RawSelect<T>> for Select<T> {
    type Error = &'static str;

    fn try_from(raw: RawSelect<T>) -> Result<Self, Self::Error> {
        let mut question = Self::new(raw.options).ok_or("`options` cannot be empty")?;
        if let Some(index) = raw.default_index {
            question = question
                .with_default_index(index)
                .ok_or("`default_index` must be the position of an option")?;
        }
        Ok(Self {
            id: raw.id,
            description: raw.description,
            allow_custom: raw.allow_custom,
            ..question
        })
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::{Value, from_value, json};

    use super::*;
    use crate::{Confirm, Inquiry};

    #[test]
    fn questions_are_deserialized() {
        assert_eq!(
            from_value::<Confirm>(json!({ "id": "a", "default": true })).unwrap(),
            Confirm::new().with_id("a").with_default(true)
        );
        assert_eq!(
            from_value::<Inquiry<i32>>(json!({ "description": "a number" })).unwrap(),
            Inquiry::new().with_description("a number")
        );
        assert_eq!(
            from_value::<Select<String>>(json!({
                "id": "stage",
                "description": "a stage",
                "options": ["CE-5", { "value": "CE-6", "description": "LMB" }, { "value": "1-7" }],
                "default_index": 2,
                "allow_custom": true,
            }))
            .unwrap(),
            Select::new([
                Choice::new("CE-5".to_owned()),
                Choice::new("CE-6".to_owned()).with_description("LMB"),
                Choice::new("1-7".to_owned()),
            ])
            .unwrap()
            .with_id("stage")
            .with_description("a stage")
            .with_default_index(2)
            .unwrap()
            .allow_custom()
        );
    }

    #[test]
    fn invalid_questions_are_not_deserialized() {
        fn error<T: serde::de::DeserializeOwned>(question: Value) -> String {
            from_value::<T>(question).err().unwrap().to_string()
        }

        assert_eq!(
            error::<Confirm>(json!({ "options": [true] })),
            "unknown field `options`, expected one of `id`, `description`, `default`"
        );
        assert_eq!(
            error::<Inquiry<i32>>(json!({ "allow_custom": true })),
            "unknown field `allow_custom`, expected one of `id`, `description`, `default`"
        );

        let invalid_option = "an option must be a value of the same type, or an object with \
                              `value` and `description`";
        let invalid_index = "`default_index` must be the position of an option";
        for (question, expected) in [
            (json!({ "options": [] }), "`options` cannot be empty"),
            (json!({ "options": [1, "x"] }), invalid_option),
            (
                json!({ "options": [{ "value": 1, "desc": "x" }] }),
                invalid_option,
            ),
            (
                json!({ "options": [1, 2], "default_index": 0 }),
                invalid_index,
            ),
            (
                json!({ "options": [1, 2], "default_index": 3 }),
                invalid_index,
            ),
            (
                json!({ "options": [1, 2], "default": 2 }),
                "unknown field `default`, expected one of `id`, `description`, `options`, \
                 `default_index`, `allow_custom`",
            ),
        ] {
            assert_eq!(error::<Select<i32>>(question), expected);
        }
    }

    #[cfg(feature = "schema")]
    #[test]
    fn schema_follows_the_rules_of_select() {
        let schema = schemars::schema_for!(Select<i64>).to_value();
        assert_eq!(schema["required"], json!(["options"]));
        assert_eq!(schema["properties"]["options"]["minItems"], 1);
        assert_eq!(schema["properties"]["default_index"]["minimum"], 1);
        assert_eq!(schema["$defs"]["Choice"]["anyOf"][0]["type"], "integer");
    }
}
