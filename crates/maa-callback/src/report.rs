use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A private request for the owner's report sender. Its contents must never be logged.
#[derive(Serialize, Deserialize)]
pub struct ReportRequest {
    /// The statistics service.
    pub subtask: ReportTarget,
    /// The destination URL.
    pub url: String,
    /// Additional HTTP headers, which may include credentials.
    pub headers: BTreeMap<String, String>,
    /// The request body, which may contain user IDs.
    pub body: String,
}

/// The service for which MaaCore prepared a report.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum ReportTarget {
    #[serde(rename = "ReportToPenguinStats")]
    PenguinStats,
    #[serde(rename = "ReportToYituliu")]
    Yituliu,
}
