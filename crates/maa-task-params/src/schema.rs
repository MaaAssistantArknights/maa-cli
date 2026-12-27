use schemars::Schema;
use serde_json::json;

/// Adds the task file's ID syntax and the rule for inferring an omitted type.
pub(crate) fn question<const CHANGE: bool>(schema: &mut Schema) {
    let Some(properties) = schema.get_mut("properties") else {
        return;
    };
    properties["id"]["pattern"] = json!(r"^[^=\s]([^=]*[^=\s])?$");
    properties["id"]["description"] = "The name for answers given in advance".into();
    if !CHANGE && properties.get("default").is_some() {
        schema.insert(
            "anyOf".to_owned(),
            json!([{ "required": ["type"] }, { "required": ["default"] }]),
        );
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use maa_question::{Inquiry, Select};
    use schemars::schema_for;

    use super::*;
    use crate::{IntTag, SelectionChange, Tagged};

    #[test]
    fn declarations_need_a_type_or_a_value_that_tells_it() {
        let inquiry = schema_for!(Tagged<IntTag, Inquiry<i64>, false>).to_value();
        let select = schema_for!(Tagged<IntTag, Select<i64>, false>).to_value();
        assert_eq!(
            inquiry["anyOf"],
            json!([{ "required": ["type"] }, { "required": ["default"] }])
        );
        assert_eq!(select["required"], json!(["options"]));
        for schema in [inquiry, select] {
            assert_eq!(schema["additionalProperties"], false);
            assert!(schema["properties"]["type"].is_object());
        }
    }

    #[test]
    fn changes_require_nothing() {
        let inquiry = schema_for!(Tagged<IntTag, Inquiry<i64>, true>).to_value();
        let select = schema_for!(Tagged<IntTag, SelectionChange<i64>, true>).to_value();
        for schema in [inquiry, select] {
            assert_eq!(schema.get("required"), None);
            assert_eq!(schema.get("anyOf"), None);
        }
    }
}
