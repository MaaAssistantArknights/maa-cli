#[repr(u8)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ClientType {
    #[default]
    Official,
    Bilibili,
    Txwy,
    YoStarEN,
    YoStarJP,
    YoStarKR,
}

use ClientType::*;

impl ClientType {
    impl_enum_utils!(ClientType, 6, Official);

    pub const fn to_str(self) -> &'static str {
        match self {
            Official => "Official",
            Bilibili => "Bilibili",
            Txwy => "txwy",
            YoStarEN => "YoStarEN",
            YoStarJP => "YoStarJP",
            YoStarKR => "YoStarKR",
        }
    }

    fn from_str_opt(s: &str) -> Option<Self> {
        // Default to Official if empty
        if s.is_empty() {
            return Some(Official);
        }

        Self::VARIANTS
            .iter()
            .find(|v| v.to_str().eq_ignore_ascii_case(s))
            .copied()
    }
}

impl ClientType {
    pub const fn to_package(self) -> &'static str {
        match self {
            Official => "com.hypergryph.arknights",
            Bilibili => "com.hypergryph.arknights.bilibili",
            YoStarEN => "com.YoStarEN.Arknights",
            YoStarJP => "com.YoStarJP.Arknights",
            YoStarKR => "com.YoStarKR.Arknights",
            Txwy => "tw.txwy.and.arknights",
        }
    }

    pub const fn to_resource(self) -> Option<&'static str> {
        match self {
            Official | Bilibili => None,
            c => Some(c.to_str()),
        }
    }

    /// Returns whether MaaCore can switch to another account of the client.
    pub const fn can_switch_account(self) -> bool {
        matches!(self, Official | Bilibili | Txwy | YoStarKR)
    }

    pub const fn server_time_zone(self) -> i8 {
        match self {
            Official | Bilibili | Txwy => 4,
            YoStarEN => -11,
            YoStarJP | YoStarKR => 5,
        }
    }

    /// The server type of sample used in the report.
    pub const fn server_report(self) -> Option<&'static str> {
        match self {
            Official | Bilibili => Some("CN"),
            YoStarEN => Some("US"),
            YoStarJP => Some("JP"),
            YoStarKR => Some("KR"),
            _ => None,
        }
    }
}

impl_unknown_error!(UnknownClientTypeError, ClientType, "client type");
impl_from_str!(ClientType, UnknownClientTypeError);

#[cfg(feature = "serde")]
impl_serde_deserialize!(ClientType, "a valid client type");

#[cfg(feature = "serde")]
impl_serde_serialize!(ClientType);

#[cfg(feature = "clap")]
impl clap::ValueEnum for ClientType {
    fn value_variants<'a>() -> &'a [Self] {
        &Self::VARIANTS
    }

    fn to_possible_value(&self) -> Option<clap::builder::PossibleValue> {
        Some(clap::builder::PossibleValue::new(self.to_str()))
    }
}

impl_debug_display!(ClientType);

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn from_u8_checks_bounds() {
        assert_eq!(ClientType::from_u8(0), Some(Official));
        assert_eq!(ClientType::from_u8(5), Some(YoStarKR));
        assert_eq!(ClientType::from_u8(6), None);
        assert_eq!(ClientType::from_u8(u8::MAX), None);
    }

    #[test]
    fn parse_accepted_spellings_and_errors() {
        for (input, expected) in [
            ("", Official),
            ("Official", Official),
            ("official", Official),
            ("Bilibili", Bilibili),
            ("BILIBILI", Bilibili),
            ("txwy", Txwy),
            ("TXWY", Txwy),
            ("YoStarEN", YoStarEN),
            ("yostaren", YoStarEN),
            ("YoStarJP", YoStarJP),
            ("YoStarKR", YoStarKR),
        ] {
            assert_eq!(input.parse(), Ok(expected), "input: {input}");
        }
        for input in ["UnknownClientType", "official ", " "] {
            assert!(input.parse::<ClientType>().is_err(), "input: {input}");
        }
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serde_accepts_case_insensitive_names_and_rejects_invalid_values() {
        use serde::{Deserialize, de::value};

        for (input, expected) in [("txwy", Txwy), ("OFFICIAL", Official)] {
            assert_eq!(
                ClientType::deserialize(value::StrDeserializer::<value::Error>::new(input))
                    .unwrap(),
                expected
            );
        }
        assert!(
            ClientType::deserialize(value::StrDeserializer::<value::Error>::new(
                "UnknownClientType"
            ))
            .is_err()
        );
        assert!(ClientType::deserialize(value::U8Deserializer::<value::Error>::new(0)).is_err());
    }
}
