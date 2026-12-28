/// Available task type for MAA
#[repr(u8)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TaskType {
    StartUp,
    CloseDown,
    Fight,
    Recruit,
    Infrast,
    Mall,
    Award,
    Roguelike,
    Copilot,
    SSSCopilot,
    ParadoxCopilot,
    Depot,
    OperBox,
    Reclamation,
    Custom,
    SingleStep,
    VideoRecognition,
    SwitchTheme,
    OperProgress,
    StrongholdProtocol,
}

impl TaskType {
    impl_enum_utils!(TaskType, 20, Self::StartUp);

    impl_from_str_opt!();

    pub const fn to_str(self) -> &'static str {
        match self {
            Self::StartUp => "StartUp",
            Self::CloseDown => "CloseDown",
            Self::Fight => "Fight",
            Self::Recruit => "Recruit",
            Self::Infrast => "Infrast",
            Self::Mall => "Mall",
            Self::Award => "Award",
            Self::Roguelike => "Roguelike",
            Self::Copilot => "Copilot",
            Self::SSSCopilot => "SSSCopilot",
            Self::ParadoxCopilot => "ParadoxCopilot",
            Self::Depot => "Depot",
            Self::OperBox => "OperBox",
            Self::Reclamation => "Reclamation",
            Self::Custom => "Custom",
            Self::SingleStep => "SingleStep",
            Self::VideoRecognition => "VideoRecognition",
            Self::SwitchTheme => "SwitchTheme",
            Self::OperProgress => "OperProgress",
            Self::StrongholdProtocol => "StrongholdProtocol",
        }
    }
}

impl_unknown_error!(UnknownTaskType, TaskType, "task type");
impl_from_str!(TaskType, UnknownTaskType);

#[cfg(feature = "serde")]
impl_serde_deserialize!(TaskType, "a valid task type");

#[cfg(feature = "serde")]
impl_serde_serialize!(TaskType);

#[cfg(feature = "ffi")]
impl maa_ffi_string::ToCString for TaskType {
    fn to_cstring(self) -> maa_ffi_string::Result<std::ffi::CString> {
        self.to_str().to_cstring()
    }
}

impl_debug_display!(TaskType);

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn parse_accepted_spellings_and_errors() {
        for (input, expected) in [
            ("StartUp", TaskType::StartUp),
            ("startup", TaskType::StartUp),
            ("CloseDown", TaskType::CloseDown),
            ("Fight", TaskType::Fight),
            ("Recruit", TaskType::Recruit),
            ("Infrast", TaskType::Infrast),
            ("Mall", TaskType::Mall),
            ("Award", TaskType::Award),
            ("Roguelike", TaskType::Roguelike),
            ("roguELike", TaskType::Roguelike),
            ("Copilot", TaskType::Copilot),
            ("SSSCopilot", TaskType::SSSCopilot),
            ("ParadoxCopilot", TaskType::ParadoxCopilot),
            ("Depot", TaskType::Depot),
            ("OperBox", TaskType::OperBox),
            ("Reclamation", TaskType::Reclamation),
            ("Custom", TaskType::Custom),
            ("SingleStep", TaskType::SingleStep),
            ("VideoRecognition", TaskType::VideoRecognition),
            ("SwitchTheme", TaskType::SwitchTheme),
            ("OperProgress", TaskType::OperProgress),
            ("StrongholdProtocol", TaskType::StrongholdProtocol),
        ] {
            assert_eq!(input.parse(), Ok(expected), "input: {input}");
        }
        for input in ["", "Unknown", "Fight "] {
            assert!(input.parse::<TaskType>().is_err(), "input: {input}");
        }
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serde_accepts_case_insensitive_names_and_rejects_invalid_values() {
        use serde::{Deserialize, de::value};

        for (input, expected) in [
            ("fight", TaskType::Fight),
            ("ssscopilot", TaskType::SSSCopilot),
        ] {
            assert_eq!(
                TaskType::deserialize(value::StrDeserializer::<value::Error>::new(input)).unwrap(),
                expected
            );
        }
        assert!(
            TaskType::deserialize(value::StrDeserializer::<value::Error>::new("Unknown")).is_err()
        );
        assert!(TaskType::deserialize(value::U64Deserializer::<value::Error>::new(17)).is_err());
    }
}
