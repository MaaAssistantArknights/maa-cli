use std::io;

/// An error that prevents a valid profile from being used.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("`{name}` was not found, install it or set `{setting}` in the profile")]
    ProgramNotFound { name: String, setting: &'static str },
    #[error("failed to resolve the emulator installation directory")]
    EmulatorRoot(#[source] io::Error),
    #[error("the emulator was not found, set its installation directory with `device.path`")]
    NoEmulator,
    #[error("the emulator path is not UTF-8")]
    EmulatorPathEncoding(#[source] maa_str_ext::Error),
    #[error("the AVD path is not UTF-8")]
    AvdPathEncoding(#[source] maa_str_ext::Error),
    #[error("failed to run `{adb_path} devices` to find a device")]
    RunAdb {
        adb_path: String,
        #[source]
        source: io::Error,
    },
    #[error("`{adb_path} devices` failed: {stderr}")]
    ListDevices { adb_path: String, stderr: String },
    #[error("no ADB device is online{}, connect one or set `device.address`", list(.0))]
    NoDevice(
        /// The devices that cannot be used, with their state.
        Vec<String>,
    ),
    #[error("several ADB devices are online{}, choose one with `device.address`", list(.0))]
    SeveralDevices(Vec<String>),
}

fn list(devices: &[String]) -> String {
    if devices.is_empty() {
        String::new()
    } else {
        format!(" ({})", devices.join(", "))
    }
}
