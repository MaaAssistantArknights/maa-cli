use maa_worker::{Connection, CoreSpec};

/// The device to control, and the MaaCore to control it with.
///
/// All values are final. Changing any of them requires opening the device again, unlike the
/// settings in a [`RunPlan`](crate::RunPlan).
#[derive(Clone, Debug, PartialEq)]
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

/// An environment that the game runs in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Env {
    /// A Waydroid session, which only exists on Linux.
    Waydroid,
}
