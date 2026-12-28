//! Fixed parameters and questions in a task file.

use maa_question::{Error, Resolver};
use maa_types::TaskType;
use serde_json::{Map, Value};

use crate::TaskParams;

/// Parameters of one task type, before applying the profile.
pub trait Parameters: Clone + Into<TaskParams> {
    /// The corresponding MaaCore task.
    const KIND: TaskType;
    /// The questions allowed for this task.
    type Inputs;

    /// Applies the fixed fields of an override.
    fn merge(&mut self, other: &Self);

    /// Fields not yet known to maa-cli.
    fn extra(&self) -> &Map<String, Value>;

    /// The path relative to the task directory, if any.
    fn filename_mut(&mut self) -> Option<&mut String>;

    /// Asks only for unset fields, reporting each question and its ID in declaration order.
    /// Returns false if the task is disabled, without asking any remaining questions.
    fn resolve(
        &mut self,
        inputs: &Self::Inputs,
        resolver: &mut Resolver<'_>,
        answered: impl FnMut(&str, Option<&str>),
    ) -> Result<bool, Error>;
}
