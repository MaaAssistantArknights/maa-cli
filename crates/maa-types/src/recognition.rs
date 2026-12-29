use std::fmt;

/// A room in the base, numbered from zero within a facility type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Room {
    pub facility: Facility,
    pub index: u32,
}

/// A type of room in the base, named as in MaaCore.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Facility {
    Control,
    Mfg,
    Trade,
    Power,
    Office,
    Reception,
    Dorm,
    Processing,
    Training,
    Recycle,
    #[cfg_attr(feature = "serde", serde(other))]
    Unknown,
}

impl fmt::Display for Facility {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Control => "Control",
            Self::Mfg => "Mfg",
            Self::Trade => "Trade",
            Self::Power => "Power",
            Self::Office => "Office",
            Self::Reception => "Reception",
            Self::Dorm => "Dorm",
            Self::Processing => "Processing",
            Self::Training => "Training",
            Self::Recycle => "Recycle",
            Self::Unknown => "Unknown",
        })
    }
}

/// Recognized operators, including intermediate results.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OperBox {
    pub done: bool,
    pub all_opers: Vec<Operator>,
    pub own_opers: Vec<OwnedOperator>,
}

/// An operator in the catalog against which the roster was recognized.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Operator {
    pub id: String,
    pub name: String,
    pub name_en: String,
    pub name_jp: String,
    pub name_kr: String,
    pub name_tw: String,
    pub rarity: i32,
    pub own: bool,
}

/// The recognized progression of an owned operator.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OwnedOperator {
    pub id: String,
    pub name: String,
    pub own: bool,
    pub elite: i32,
    pub level: i32,
    pub potential: i32,
    pub rarity: i32,
}
