/// Calls a macro with every task in discriminant order and the name of its
/// optional result type. The result types are resolved by the consumer.
#[macro_export]
macro_rules! task_types {
    ($callback:ident) => {
        $callback! {
            StartUp,
            CloseDown,
            Fight(FightDetail),
            Recruit(RecruitDetail),
            Infrast(InfrastDetail),
            Mall,
            Award,
            Roguelike(RoguelikeDetail),
            Copilot,
            SSSCopilot,
            ParadoxCopilot,
            Depot(Depot),
            OperBox(OperBox),
            Reclamation,
            Custom,
            SingleStep,
            VideoRecognition,
            SwitchTheme,
            OperProgress,
            StrongholdProtocol,
        }
    };
}

macro_rules! define_task_type {
    ($($name:ident $(($detail:ident))?,)*) => {
        /// Available task types for MaaCore.
        #[repr(u8)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[derive(Clone, Copy, PartialEq, Eq)]
        pub enum TaskType {
            $($name,)*
        }

        impl TaskType {
            impl_enum_utils!(TaskType, [$(stringify!($name)),*].len(), Self::StartUp);
            impl_from_str_opt!();

            pub const fn to_str(self) -> &'static str {
                match self {
                    $(Self::$name => stringify!($name),)*
                }
            }
        }
    };
}

task_types!(define_task_type);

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
        let names = [
            ("StartUp", TaskType::StartUp),
            ("CloseDown", TaskType::CloseDown),
            ("Fight", TaskType::Fight),
            ("Recruit", TaskType::Recruit),
            ("Infrast", TaskType::Infrast),
            ("Mall", TaskType::Mall),
            ("Award", TaskType::Award),
            ("Roguelike", TaskType::Roguelike),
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
        ];
        assert_eq!(TaskType::VARIANTS, names.map(|(_, kind)| kind));
        for (input, expected) in names {
            assert_eq!(input.parse(), Ok(expected), "input: {input}");
            assert_eq!(input.to_ascii_lowercase().parse(), Ok(expected));
        }
        assert_eq!("roguELike".parse(), Ok(TaskType::Roguelike));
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
