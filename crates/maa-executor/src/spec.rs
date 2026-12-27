use maa_worker::{Connection, CoreSpec};
use serde::{Deserialize, Serialize};

use crate::{
    env::Environment,
    error::{Error, Result},
};

/// The device to control, and the MaaCore to control it with.
///
/// All values are final. Changing any of them requires opening the device again, unlike the
/// settings in a [`RunPlan`](crate::RunPlan).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceSpec {
    /// The MaaCore library and resources to load.
    pub core: CoreSpec,
    /// The settings for connecting to the device.
    ///
    /// The address must be empty for [`Env::Waydroid`], which only has one while it is running. It
    /// may be empty for MuMu to use the address reported by its manager. [`Env::Avd`] needs
    /// `emulator-N`, where `N` is the port of its console, which is an even number.
    ///
    /// With [`TouchMode::MacPlayTools`](maa_types::TouchMode::MacPlayTools), the device is a game
    /// of PlayCover, which is started as an app before the login.
    pub connection: Connection,
    /// The environment that a run can start and stop, or `None` if there is none.
    pub environment: Option<Env>,
}

impl DeviceSpec {
    /// Checks everything that does not depend on the state of the device.
    ///
    /// [`Executor::open`](crate::Executor::open) does this as well.
    ///
    /// # Errors
    ///
    /// - [`Error::InvalidSpec`]: The address is missing or must not be set.
    /// - [`Error::Env`]: The environment is unsupported or its settings are invalid.
    pub fn check(&self) -> Result<()> {
        match (&self.environment, self.connection.address.is_empty()) {
            (Some(Env::Waydroid), false) => {
                return Err(Error::InvalidSpec(
                    "Waydroid chooses the address, so it cannot be set",
                ));
            }
            (None | Some(Env::LdPlayer { .. }), true) => {
                return Err(Error::InvalidSpec("the address is missing"));
            }
            _ => {}
        }
        Environment::new(self)?;
        Ok(())
    }
}

/// An environment that the game runs in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Env {
    /// A Windows MuMu instance controlled by MuMuManager.exe.
    MuMu { manager: String, index: u16 },
    /// An LDPlayer instance controlled by ldconsole.exe.
    #[serde(rename = "LDPlayer")]
    LdPlayer { manager: String, index: u16 },
    /// A Waydroid session, which only exists on Linux.
    Waydroid,
    /// An Android Virtual Device at a fixed emulator console port.
    #[serde(rename = "AVD")]
    Avd {
        /// The name reported by `emulator -list-avds`.
        name: String,
        /// The path of the emulator executable.
        emulator: String,
        /// Additional arguments to start it with.
        args: Vec<String>,
    },
}
