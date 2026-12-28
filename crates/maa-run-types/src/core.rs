//! Public events derived from MaaCore callbacks in the worker process.

use std::{collections::BTreeMap, fmt};

use maa_types::{MessageKind, OperBox, Room, TaskType};
use serde::{Deserialize, Serialize};

/// A task or device event that can be displayed or replayed by a client.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoreEvent {
    /// An unrecognized callback kind or action. Its payload stays in the worker.
    Unknown(MessageKind),
    /// The worker could not decode a known callback. No input or error text is exposed.
    Malformed(MessageKind),
    InitializationFailed,
    Connection(ConnectionEvent),
    TaskStarted(TaskType),
    TaskCompleted(TaskType),
    TaskStopped(TaskType),
    TaskFailed(TaskType),
    AllTasksCompleted,
    /// During login the game can dismiss this dialog and continue by itself.
    GameOffline {
        during_login: bool,
        after_battle: bool,
    },
    /// The name shown on the game's account selection screen.
    AccountSwitched(String),
    GameStartFailed,
    CopilotFileReadError,
    RecruitFailed(String),
    DropRecognitionFailed,
    PenguinReportFailed,
    InvalidStage,
    AutoDeployFailed,

    /// One operation started. Use the most recent series length, or one if unknown.
    BattleStarted,
    /// The recognized number of battles in a single operation.
    BattleSeries(u32),
    /// One stone was used. The optional counter is cumulative for the current attempt.
    StoneUsed(Option<u32>),
    MedicineUsed {
        count: u32,
        expiring: bool,
    },
    Sanity {
        current: i64,
        max: i64,
    },
    /// Drops from one operation. A missing stage or item ID prevents counting the operation.
    StageDrops {
        stage: Option<String>,
        drops: Vec<StageDrop>,
    },

    TagsRefreshed,
    Recruited,
    RecruitTip(String),
    RecruitResult {
        level: u32,
        tags: Vec<String>,
    },
    TagsSelected(Vec<String>),
    TagRefreshCount(u32),

    EnteredFacility(Room),
    ProductIncorrect,
    ProductUnknown,
    ProductChanged,
    NotEnoughStaff,
    FacilityProduct {
        room: Option<Room>,
        product: String,
    },
    RoomOperators {
        room: Option<Room>,
        names: Vec<String>,
        candidates: Option<Vec<String>>,
    },
    DormDoubleConfirmed,

    /// One exploration started, with its sequence number if known.
    ExplorationStarted(Option<u32>),
    ExplorationAbandoned,
    AbandonConfirmed,
    ExplorationConfirmed,
    ExplorationPassed,
    ExplorationFailed,
    MissionCompleted,
    MissionFailed,
    TraderEntered,
    SafeHouseEntered,
    CombatEntered,
    EmergencyEntered,
    DreadfulFoe,
    InvestmentFull,
    SpecialItemBought,
    CombatStarted(String),
    StageInfoError,
    Investment {
        count: i64,
        total: Option<i64>,
        deposit: Option<i64>,
    },
    Settlement {
        exp: Option<i64>,
    },

    MissionStarted,
    Formation(Vec<String>),
    FormationSelected(String),
    CopilotAction {
        action: String,
        target: String,
    },
    SssStage(String),
    SssSettlement(String),
    SssPassed,
    UnsupportedLevel,

    Depot(Depot),
    OperBox(OperBox),
}

/// A controller event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionEvent {
    UuidGot,
    Failed(ConnectionFailure),
    ResolutionGot { width: i64, height: i64 },
    Connected,
    Disconnect,
    ResolutionChanged,
    Reconnecting { times: i64 },
    Reconnected,
    ScreencapFailed,
    FastestWayToScreencap { method: String, cost: i64 },
    ScreencapCost { avg: i64, min: i64, max: i64 },
}

impl ConnectionEvent {
    /// Returns whether the device must be connected again.
    pub fn lost(&self) -> bool {
        matches!(self, Self::Disconnect | Self::ResolutionChanged)
    }
}

/// A connection problem with the reason provided by MaaCore, if available.
///
/// MaaCore may still succeed with a fallback configuration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionFailure {
    ConnectFailed {
        reason: Option<String>,
    },
    UnsupportedResolution {
        reason: Option<String>,
        /// The reported width and height in pixels.
        size: Option<(i64, i64)>,
    },
    ResolutionError {
        reason: Option<String>,
    },
    TouchModeNotAvailable,
    UnsupportedPlayTools {
        reason: Option<String>,
    },
}

impl fmt::Display for ConnectionFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (name, reason, size) = match self {
            Self::ConnectFailed { reason } => ("ConnectFailed", reason, None),
            Self::UnsupportedResolution { reason, size } => {
                ("UnsupportedResolution", reason, *size)
            }
            Self::ResolutionError { reason } => ("ResolutionError", reason, None),
            Self::TouchModeNotAvailable => return f.write_str("TouchModeNotAvailable"),
            Self::UnsupportedPlayTools { reason } => ("UnsupportedPlayTools", reason, None),
        };
        f.write_str(name)?;
        if let Some(reason) = reason {
            write!(f, ": {reason}")?;
        }
        if let Some((width, height)) = size {
            write!(f, " ({width} × {height})")?;
        }
        Ok(())
    }
}

/// A single drop. Without the ID it can be shown, but not counted towards a limit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageDrop {
    pub id: Option<String>,
    pub name: String,
    pub quantity: u32,
}

/// Recognized depot quantities by item ID, including intermediate results.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Depot {
    pub done: bool,
    pub data: BTreeMap<String, u64>,
}
