//! Scalar task parameters. MaaCore reads these integers as C++ int.

use std::{
    fmt,
    path::{Path, PathBuf},
    str::FromStr,
};

use serde::{Deserialize, Serialize};
use serde_json::Number;

/// A UTF-8 file reference in a task.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TaskPath(pub String);

impl TaskPath {
    /// Expands a relative path, preserving empty and absolute paths.
    pub fn resolve(&self, base: &Path) -> PathBuf {
        if self.0.is_empty() {
            PathBuf::new()
        } else {
            base.join(&self.0)
        }
    }
}

impl FromStr for TaskPath {
    type Err = std::convert::Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self(value.to_owned()))
    }
}

impl fmt::Display for TaskPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// An integer in the inclusive range accepted by a task parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "i32")]
pub struct BoundedInt<const MIN: i32, const MAX: i32>(i32);

impl<const MIN: i32, const MAX: i32> BoundedInt<MIN, MAX> {
    pub const MIN: Self = {
        assert!(MIN <= MAX);
        Self(MIN)
    };

    pub const fn get(self) -> i32 {
        self.0
    }
}

impl<const MIN: i32, const MAX: i32> TryFrom<i32> for BoundedInt<MIN, MAX> {
    type Error = String;

    fn try_from(value: i32) -> Result<Self, String> {
        if (MIN..=MAX).contains(&value) {
            Ok(Self(value))
        } else {
            Err(format!("expected {MIN}..={MAX}, got {value}"))
        }
    }
}

impl<const MIN: i32, const MAX: i32> FromStr for BoundedInt<MIN, MAX> {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, String> {
        value.parse::<i32>().map_err(|e| e.to_string())?.try_into()
    }
}

impl<const MIN: i32, const MAX: i32> fmt::Display for BoundedInt<MIN, MAX> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(feature = "schema")]
impl<const MIN: i32, const MAX: i32> schemars::JsonSchema for BoundedInt<MIN, MAX> {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        format!("Int_{MIN}_{MAX}").into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "integer", "minimum": MIN, "maximum": MAX })
    }
}

#[cfg(feature = "template")]
impl<const MIN: i32, const MAX: i32> crate::InputSpec for BoundedInt<MIN, MAX> {
    type Fields = crate::Ask<crate::IntTag, Self>;
}

pub type Count = BoundedInt<0, { i32::MAX }>;
impl Count {
    /// Returns what is left after subtracting completed work, down to zero.
    pub fn remaining(self, done: i64) -> Self {
        Self((i64::from(self.0) - done.max(0)).max(0) as i32)
    }
}

pub type PositiveCount = BoundedInt<1, { i32::MAX }>;
pub type Series = BoundedInt<-1, 10>;
pub type Difficulty = BoundedInt<-1, { i32::MAX }>;
pub type RecruitmentTime = BoundedInt<60, 540>;

/// A morale threshold. Preserve integer answers as integers on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Number")]
pub struct Threshold(Number);

#[cfg(feature = "schema")]
impl schemars::JsonSchema for Threshold {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Threshold".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "number", "minimum": 0, "maximum": 1 })
    }
}

impl TryFrom<Number> for Threshold {
    type Error = &'static str;

    fn try_from(value: Number) -> Result<Self, Self::Error> {
        if value.as_f64().is_some_and(|n| (0.0..=1.0).contains(&n)) {
            Ok(Self(value))
        } else {
            Err("expected a threshold between 0 and 1")
        }
    }
}

impl From<BoundedInt<0, 1>> for Threshold {
    fn from(value: BoundedInt<0, 1>) -> Self {
        Self(value.get().into())
    }
}

impl FromStr for Threshold {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, String> {
        value
            .parse::<Number>()
            .map_err(|e| e.to_string())?
            .try_into()
            .map_err(String::from)
    }
}

impl fmt::Display for Threshold {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

// Numeric choices must use the same discriminants in files, command-line answers and schemas.
macro_rules! numeric_enum {
    ($name:ident { $($variant:ident = $value:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(try_from = "i32", into = "i32")]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema_repr))]
        #[repr(i32)]
        pub enum $name { $($variant = $value),+ }

        impl From<$name> for i32 {
            fn from(value: $name) -> Self { value as i32 }
        }

        impl TryFrom<i32> for $name {
            type Error = String;

            fn try_from(value: i32) -> Result<Self, String> {
                match value {
                    $($value => Ok(Self::$variant),)+
                    _ => Err(format!("expected one of {:?}, got {value}", [$($value),+])),
                }
            }
        }

        impl FromStr for $name {
            type Err = String;

            fn from_str(value: &str) -> Result<Self, String> {
                value.parse::<i32>().map_err(|e| e.to_string())?.try_into()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { (*self as i32).fmt(f) }
        }

        #[cfg(feature = "template")]
        impl crate::field::FieldType for $name {}

        #[cfg(feature = "template")]
        impl crate::InputSpec for $name {
            type Fields = crate::Ask<crate::IntTag, Self>;
        }
    };
}

numeric_enum!(FormationIndex { Current = 0, First = 1, Second = 2, Third = 3, Fourth = 4 });
numeric_enum!(SupportUnitUsage { None = 0, WhenNeeded = 1, Specific = 2, Random = 3 });
numeric_enum!(ExtraTagsMode { None = 0, Extra = 1, RareOnly = 2 });
numeric_enum!(InfrastMode { Default = 0, Custom = 10000, Rotation = 20000 });
numeric_enum!(RoguelikeMode {
    Exp = 0, Investment = 1, Collectible = 4, CollapsalParadigms = 5, MonthlySquad = 6,
    DeepExploration = 7, FastPass = 10001, FindPlaytime = 20001,
    BlackFlowBabyAnimal = 30001, BlackFlowStartRun = 30003,
});
numeric_enum!(PlaytimeTarget { Ling = 1, Shu = 2, Nian = 3 });
numeric_enum!(ReclamationMode { NoSave = 0, InSave = 1, RA1 = 16, RA15 = 32, RA4 = 48 });
numeric_enum!(IncrementMode { Click = 0, Hold = 1 });
numeric_enum!(BadgeTarget { Gold = 3, Rainbow = 6 });
numeric_enum!(ConfirmLevel { Calculate = -1, One = 1, Two = 2, Three = 3, Four = 4, Five = 5, Six = 6 });

macro_rules! string_enum {
    ($name:ident { $($variant:ident $(= $wire:literal)?),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        pub enum $name { $($(#[serde(rename = $wire)])? $variant),+ }

        impl FromStr for $name {
            type Err = serde::de::value::Error;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Self::deserialize(serde::de::value::StrDeserializer::new(value))
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(match self { $(Self::$variant => string_enum!(@wire $variant $($wire)?)),+ })
            }
        }

        #[cfg(feature = "template")]
        impl crate::field::FieldType for $name {}

        #[cfg(feature = "template")]
        impl crate::InputSpec for $name {
            type Fields = crate::Ask<crate::StringTag, Self>;
        }
    };
    (@wire $variant:ident $wire:literal) => { $wire };
    (@wire $variant:ident) => { stringify!($variant) };
}

string_enum!(RecruitmentLevel { Three = "3", Four = "4", Five = "5", Six = "6" });
string_enum!(Facility {
    Mfg,
    Trade,
    Power,
    Control,
    Reception,
    Office,
    Recycle,
    Dorm,
    Processing,
    Training,
    AssistantChange
});
string_enum!(Drones { NotUse = "_NotUse", Money, SyntheticJade, CombatRecord, PureGold, OriginStone, Chip });
string_enum!(RoguelikeTheme {
    Phantom,
    Mizuki,
    Sami,
    Sarkaz,
    JieGarden,
    BlackFlow
});
string_enum!(BlackFlowAnimal {
    Cat = "swaddled_cat", Dog = "swaddled_dog", Cerberus = "swaddled_cerberus",
    FeatheredSerpent = "swaddled_feathered_serpent",
});
string_enum!(BlackFlowReward {
    UnnumberedItem = "unnumbered_item", SurveyAdvance = "survey_advance",
    SpaceLease = "space_lease", RegressionCompensation = "regression_compensation",
    ForestRide = "forest_ride", NestParasitism = "nest_parasitism", Pegasus = "pegasus",
    Hippogriff = "hippogriff", Dragon = "dragon", Hydra = "hydra", BaiZe = "bai_ze", GoldenCrow = "golden_crow",
});
impl BlackFlowReward {
    /// The reward's bit in MaaCore's blackflow_start_rewards mask, in declaration order.
    pub const fn bit(self) -> i32 {
        1 << (self as i32)
    }
}
string_enum!(Diagnostics { Normal = "normal", Detailed = "detailed", Full = "full" });
string_enum!(ReclamationTheme {
    Tales,
    RelaunchAnchor
});
string_enum!(StrongholdMode { Score = "score", Badge = "badge" });
string_enum!(StrongholdTheme {
    Regulation,
    Alliance
});
string_enum!(StepType { Copilot = "copilot" });
string_enum!(StepSubtype { Stage = "stage", Start = "start", Action = "action" });
