//! Fixed parameters and questions in a task file.

use std::path::Path;

use maa_question::Resolver;
use serde::{Deserialize, Deserializer, de::Error as _};

use crate::{TaskContext, TaskParams};

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// The fixed parameters, inputs and overrides of one task type.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(
    deny_unknown_fields,
    bound(deserialize = "C: Deserialize<'de>, P: Deserialize<'de>, I: Deserialize<'de>")
)]
pub struct TaskTemplate<C, P: Default, I: Default> {
    /// Only for display.
    pub(crate) name: Option<String>,
    /// The task is skipped unless this is met.
    #[serde(rename = "if")]
    pub(crate) condition: Option<C>,
    /// The parameters of MaaCore, see <https://docs.maa.plus/en-us/protocol/integration.html>.
    #[serde(default)]
    pub(crate) params: P,
    /// The parameters to ask for before the run.
    #[serde(default)]
    pub(crate) inputs: I,
    /// Fixed values to apply before asking for inputs.
    #[cfg_attr(feature = "schema", schemars(length(min = 1)))]
    #[serde(default, deserialize_with = "deserialize_overrides")]
    overrides: Vec<Override<C, P>>,
    /// Which overrides to apply if the conditions of several are met.
    #[serde(default)]
    override_strategy: OverrideStrategy,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct Override<C, P> {
    #[serde(rename = "if")]
    condition: C,
    params: P,
}

fn deserialize_overrides<'de, D: Deserializer<'de>, C: Deserialize<'de>, P: Deserialize<'de>>(
    de: D,
) -> Result<Vec<Override<C, P>>, D::Error> {
    let overrides = Vec::deserialize(de)?;
    if overrides.is_empty() {
        return Err(D::Error::custom("`overrides` cannot be empty"));
    }
    Ok(overrides)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
enum OverrideStrategy {
    /// Apply the first override whose condition is met.
    #[default]
    First,
    /// Apply all overrides whose condition is met, in order.
    Merge,
}

pub(crate) fn read_task_template<'de, D, C, P, I>(
    de: D,
) -> Result<Box<TaskTemplate<C, P, I>>, D::Error>
where
    D: Deserializer<'de>,
    C: Deserialize<'de>,
    P: ResolveParams<Inputs = I> + Deserialize<'de>,
    I: Default + Deserialize<'de>,
{
    let mut task: Box<TaskTemplate<C, P, I>> =
        serde_path_to_error::deserialize(de).map_err(D::Error::custom)?;
    task.params
        .prepare(&mut task.inputs)
        .map_err(D::Error::custom)?;
    Ok(task)
}

impl<C, P: ResolveParams<Inputs = I>, I: Default> TaskTemplate<C, P, I> {
    pub(crate) fn resolve(
        &self,
        context: &TaskContext,
        resolver: &mut Resolver<'_>,
        config_dir: &Path,
        mut is_met: impl FnMut(&C) -> Result<bool, BoxError>,
        answered: impl FnMut(&str, Option<&str>),
    ) -> Result<Option<(TaskParams, Vec<usize>)>, ResolveError> {
        let mut params = self.params.clone();
        let mut overrides = Vec::new();
        for (index, item) in self.overrides.iter().enumerate() {
            if is_met(&item.condition).map_err(ResolveError::Condition)? {
                params.merge(&item.params);
                overrides.push(index);
                if self.override_strategy == OverrideStrategy::First {
                    break;
                }
            }
        }

        let Some(params) = params.resolve(&self.inputs, resolver, config_dir, answered)? else {
            return Ok(None);
        };
        let params = params.build(context).map_err(ResolveError::Parameters)?;
        Ok(Some((params, overrides)))
    }
}

/// Applies overrides, resolves questions and expands paths for a task file.
pub trait ResolveParams: crate::BuildParams + Clone + Default {
    /// The questions allowed for this task.
    type Inputs: Default;

    /// Checks fixed parameters and prepares questions for the task file.
    fn prepare(&self, inputs: &mut Self::Inputs) -> Result<(), String>;

    /// Applies the fixed fields of an override.
    fn merge(&mut self, other: &Self);

    /// Returns `None` for a disabled task before asking other questions or resolving paths.
    fn resolve(
        self,
        inputs: &Self::Inputs,
        resolver: &mut Resolver<'_>,
        config_dir: &Path,
        answered: impl FnMut(&str, Option<&str>),
    ) -> Result<Option<Self>, ResolveError>;
}

/// A failure while resolving an enabled task.
#[derive(Debug, thiserror::Error)]
pub enum ResolveError {
    #[error("failed to evaluate an override condition")]
    Condition(#[source] BoxError),
    #[error("{0}")]
    Parameters(&'static str),
    #[error("failed to get an input")]
    Input(#[from] maa_question::Error),
    #[error("the path of a file is not valid UTF-8")]
    Filename(#[from] maa_str_ext::Error),
}
