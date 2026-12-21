use maa_types::ClientType;

/// The settings of a profile that decide the parameters of tasks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskContext {
    pub client_type: ClientType,
    /// The account to log in to if the task file has no sessions.
    pub account: Option<String>,
    /// `None` if reporting is disabled.
    pub penguin: Option<Report>,
    /// `None` if reporting is disabled.
    pub yituliu: Option<Report>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub id: Option<String>,
}
