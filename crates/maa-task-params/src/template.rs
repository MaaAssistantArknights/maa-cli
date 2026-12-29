//! Fixed parameters and questions in a task file.

use std::path::Path;

use maa_question::Resolver;
use maa_types::TaskType;
use serde_json::{Map, Value};

use crate::Resolved;

/// Parameters of one task type, before applying the profile.
pub trait Template: Clone {
    /// The corresponding MaaCore task.
    const KIND: TaskType = Self::Resolved::KIND;
    /// Parameters ready to receive profile settings.
    type Resolved: Resolved;
    /// The questions allowed for this task.
    type Inputs;

    /// Applies the fixed fields of an override.
    fn merge(&mut self, other: &Self);

    /// Fields not yet known to maa-cli.
    fn extra(&self) -> &Map<String, Value>;

    /// Consumes the merged template and returns resolved parameters, or `None` if disabled.
    fn resolve(
        self,
        inputs: &Self::Inputs,
        resolver: &mut Resolver<'_>,
        config_dir: &Path,
        answered: impl FnMut(&str, Option<&str>),
    ) -> Result<Option<Self::Resolved>, ResolveError>;
}

/// A failure while resolving an enabled task or asking whether to enable it.
#[derive(Debug, thiserror::Error)]
pub enum ResolveError {
    #[error("failed to get an input")]
    Input(#[from] maa_question::Error),
    #[error("the path of a file is not valid UTF-8")]
    Filename(#[from] maa_str_ext::Error),
    #[error("{0}")]
    Parameters(&'static str),
}
