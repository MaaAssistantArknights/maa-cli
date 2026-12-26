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
    /// must not be empty otherwise.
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
    /// - [`Error::Env`]: The environment is not available on this operating system.
    pub fn check(&self) -> Result<()> {
        match (self.environment, self.connection.address.is_empty()) {
            (Some(Env::Waydroid), false) => {
                return Err(Error::InvalidSpec(
                    "Waydroid chooses the address, so it cannot be set",
                ));
            }
            (None, true) => {
                return Err(Error::InvalidSpec("the address is missing"));
            }
            _ => {}
        }
        Environment::new(self)?;
        Ok(())
    }
}

/// An environment that the game runs in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Env {
    /// A Waydroid session, which only exists on Linux.
    Waydroid,
}
