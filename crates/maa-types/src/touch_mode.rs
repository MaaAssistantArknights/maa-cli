#[repr(u8)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Default, Clone, Copy, PartialEq)]
/// Method to emulate touch input
pub enum TouchMode {
    #[default]
    /// Usable on all emulators, containers, and real devices, but touch emulation is not perfect
    Adb,
    /// Have better touch emulation than Adb, but may not work on some platforms
    MiniTouch,
    /// A port of MiniTouch, with better touch emulation and works for most of platforms,
    /// recommended for most users
    MaaTouch,
    /// A special touch mode that not works with Android but works with iOS app running on Mac with
    /// PlayCover. If you are connected to PlayCover, you must use this mode.
    ///
    /// If you use preset `PlayCover`, you can ignore this option as it's set automatically.
    MacPlayTools,
    /// A MaaFramework-based ADB controller that enables emulator-specific fast screencap support,
    /// such as Android Emulator AVD extras.
    MaaFwAdb,
    /// Sends touches through the Android Emulator console, with MaaTouch as a fallback.
    ModAvdExtras,
}

impl TouchMode {
    impl_enum_utils!(TouchMode, 6, TouchMode::Adb);

    impl_from_str_opt!();

    /// Convert TouchMode to a static string slice
    pub const fn to_str(self) -> &'static str {
        match self {
            TouchMode::Adb => "adb",
            TouchMode::MiniTouch => "minitouch",
            TouchMode::MaaTouch => "maatouch",
            TouchMode::MacPlayTools => "MacPlayTools",
            TouchMode::MaaFwAdb => "MaaFwAdb",
            TouchMode::ModAvdExtras => "ModAvdExtras",
        }
    }
}

impl_unknown_error!(UnknownTouchModeError, TouchMode, "touch mode");
impl_from_str!(TouchMode, UnknownTouchModeError);

#[cfg(feature = "serde")]
impl_serde_deserialize!(TouchMode, "a valid touch mode");

#[cfg(feature = "serde")]
impl_serde_serialize!(TouchMode);

#[cfg(feature = "ffi")]
impl maa_ffi_string::ToCString for TouchMode {
    fn to_cstring(self) -> maa_ffi_string::Result<std::ffi::CString> {
        self.to_str().to_cstring()
    }
}

impl_debug_display!(TouchMode);

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn parse_accepted_spellings_and_errors() {
        for (input, expected) in [
            ("adb", TouchMode::Adb),
            ("ADB", TouchMode::Adb),
            ("minitouch", TouchMode::MiniTouch),
            ("MiniTouch", TouchMode::MiniTouch),
            ("maatouch", TouchMode::MaaTouch),
            ("MAATouch", TouchMode::MaaTouch),
            ("macplaytools", TouchMode::MacPlayTools),
            ("MacPlayTools", TouchMode::MacPlayTools),
            ("maafwadb", TouchMode::MaaFwAdb),
            ("MaaFwAdb", TouchMode::MaaFwAdb),
            ("modavdextras", TouchMode::ModAvdExtras),
            ("ModAvdExtras", TouchMode::ModAvdExtras),
        ] {
            assert_eq!(input.parse(), Ok(expected), "input: {input}");
        }
        for input in ["", "Unknown"] {
            assert!(input.parse::<TouchMode>().is_err(), "input: {input}");
        }
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serde_accepts_case_insensitive_names_and_rejects_invalid_values() {
        use serde::{Deserialize, de::value};

        for (input, expected) in [
            ("maatouch", TouchMode::MaaTouch),
            ("MAATOUCH", TouchMode::MaaTouch),
        ] {
            assert_eq!(
                TouchMode::deserialize(value::StrDeserializer::<value::Error>::new(input)).unwrap(),
                expected
            );
        }
        assert!(
            TouchMode::deserialize(value::StrDeserializer::<value::Error>::new("Unknown")).is_err()
        );
        assert!(TouchMode::deserialize(value::U64Deserializer::<value::Error>::new(5)).is_err());
    }
}
