use std::{io, path::PathBuf};

/// An error that prevents a valid profile from being used.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("failed to resolve the BlueStacks path")]
    BlueStacksPath(#[source] io::Error),
    #[error("the BlueStacks path is not UTF-8")]
    BlueStacksEncoding(#[source] maa_str_ext::Error),
    #[error("Waydroid has no fixed address, remove `{0}`")]
    WaydroidAddress(String),
    #[error("failed to resolve `device.extras`")]
    AvdRoot(#[source] io::Error),
    #[error("the AVD path is not UTF-8")]
    AvdPathEncoding(#[source] maa_str_ext::Error),
    #[error("ModAVDExtras library not found at {}, check `device.extras`", .0.display())]
    MissingAvdLibrary(PathBuf),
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
