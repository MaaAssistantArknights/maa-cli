//! Entries in task parameter lists.

use serde::{Deserialize, Deserializer, Serialize, de::Error as _};
#[cfg(feature = "schema")]
use serde_json::Value;

use crate::BoundedInt;

/// A plan in a Copilot task. MaaCore derives the navigation code from the file by default.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CopilotEntry {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_raid: Option<bool>,
    pub filename: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nav_name_override: Option<String>,
}

/// An operator to add during automatic squad formation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AdditionalOperator {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Values outside 1–3 keep the in-game default skill.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill: Option<i32>,
}

/// An opening recruit in a Roguelike run.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct StartingOperator {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub use_support: Option<bool>,
    pub name: String,
}

/// A Paradox Simulation plan, with the ID reported in load callbacks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ParadoxEntry {
    pub id: i32,
    pub filename: String,
}

/// All plans in a Paradox Simulation list must use the same representation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum ParadoxList {
    Paths(Vec<String>),
    Entries(Vec<ParadoxEntry>),
}

/// Operator class for a training plan. MaaCore can infer it from an unambiguous name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum OperatorRole {
    Name(#[serde(deserialize_with = "role_name")] OperatorClass),
    Index(BoundedInt<0, 8>),
}

/// Class names as written by the WPF client.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(transform = case_insensitive_names))]
pub enum OperatorClass {
    Unknown,
    Pioneer,
    Warrior,
    Tank,
    Sniper,
    Caster,
    Medic,
    Support,
    Special,
}

// JSON Schema patterns have no portable case-insensitive flag.
#[cfg(feature = "schema")]
fn case_insensitive_names(schema: &mut schemars::Schema) {
    use std::fmt::Write as _;

    let Some(Value::Array(names)) = schema.remove("enum") else {
        return;
    };
    let mut pattern = String::from("^(");
    for (i, name) in names.iter().filter_map(Value::as_str).enumerate() {
        if i != 0 {
            pattern.push('|');
        }
        for c in name.chars() {
            let _ = write!(
                pattern,
                "[{}{}]",
                c.to_ascii_uppercase(),
                c.to_ascii_lowercase()
            );
        }
    }
    pattern.push_str(")$");
    schema.insert("pattern".into(), pattern.into());
    schema.insert("examples".into(), names.into());
}

// MaaCore matches class names without regard to ASCII case.
fn role_name<'de, D: Deserializer<'de>>(de: D) -> Result<OperatorClass, D::Error> {
    let mut name = String::deserialize(de)?;
    name.make_ascii_lowercase();
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    OperatorClass::deserialize(serde::de::value::StringDeserializer::new(name))
}

/// Target promotion, skill level and mastery levels for one operator.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ProgressPlan {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<OperatorRole>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elite: Option<BoundedInt<1, 2>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_level: Option<BoundedInt<2, 7>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_mastery: Option<[BoundedInt<0, 3>; 3]>,
    #[serde(deserialize_with = "operator_name")]
    #[cfg_attr(feature = "schema", schemars(regex(pattern = r"\S")))]
    pub name: String,
}

fn operator_name<'de, D: Deserializer<'de>>(de: D) -> Result<String, D::Error> {
    let name = String::deserialize(de)?;
    if name.trim().is_empty() {
        return Err(D::Error::custom("operator name must not be blank"));
    }
    Ok(name)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_json::{from_value, json};

    use super::*;

    #[test]
    fn plan_lists_reject_unknown_fields_and_mixed_formats() {
        let entry = json!({"filename": "a", "nav_name_override": null});
        let plan = from_value::<CopilotEntry>(entry).unwrap();
        assert_eq!(json!(plan), json!({"filename": "a"}));

        assert!(from_value::<CopilotEntry>(json!({"filename": "a", "future": true})).is_err());
        let record = json!({"id": 1, "filename": "b"});
        assert!(from_value::<ParadoxList>(json!(["a", record])).is_err());
        let records = json!([record]);
        assert_eq!(
            json!(from_value::<ParadoxList>(records.clone()).unwrap()),
            records
        );
    }

    #[test]
    fn training_targets() {
        let plan = json!({"name": "A", "role": "Pioneer", "elite": 2, "skill_level": 7, "skill_mastery": [0, 1, 3]});
        assert_eq!(
            json!(from_value::<ProgressPlan>(plan.clone()).unwrap()),
            plan
        );
        for role in [json!(4), json!("sNiPeR")] {
            assert!(from_value::<ProgressPlan>(json!({"name": "A", "role": role})).is_ok());
        }
        for (field, value) in [
            ("name", json!(" ")),
            ("role", json!("Drone")),
            ("role", json!(9)),
            ("elite", json!(0)),
            ("name", json!(null)),
            ("skill_level", json!(8)),
            ("skill_mastery", json!([1, 2])),
            ("skill_mastery", json!([1, 2, 4])),
            ("unknown", json!(1)),
        ] {
            let mut invalid = plan.clone();
            invalid[field] = value;
            assert!(from_value::<ProgressPlan>(invalid).is_err(), "{field}");
        }
    }
}
