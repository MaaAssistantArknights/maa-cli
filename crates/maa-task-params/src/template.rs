//! Fixed parameters and questions in a task file.

use maa_question::{Error, Resolver};
use maa_types::TaskType;
use serde_json::{Map, Value};

use crate::{ParadoxList, TaskParams};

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

    /// Asks only for unset fields, reporting each question and its ID in declaration order.
    /// Returns false if the task is disabled, without asking any remaining questions.
    fn resolve(
        &mut self,
        inputs: &Self::Inputs,
        resolver: &mut Resolver<'_>,
        answered: impl FnMut(&str, Option<&str>),
    ) -> Result<bool, Error>;
}

impl TaskParams {
    /// Resolves file paths declared by this task, including each plan in a list.
    pub fn resolve_paths<E>(
        &mut self,
        mut resolve: impl FnMut(&mut String) -> Result<(), E>,
    ) -> Result<(), E> {
        let filename = match self {
            Self::Infrast(p) => &mut p.filename,
            Self::SSSCopilot(p) => &mut p.filename,
            Self::VideoRecognition(p) => &mut p.filename,
            Self::Copilot(p) => {
                if let Some(path) = &mut p.operbox_data_path {
                    resolve(path)?;
                }
                if let Some(plans) = &mut p.copilot_list {
                    for plan in plans {
                        resolve(&mut plan.filename)?;
                    }
                }
                &mut p.filename
            }
            Self::ParadoxCopilot(p) => {
                match &mut p.list {
                    Some(ParadoxList::Paths(paths)) => {
                        for path in paths {
                            resolve(path)?;
                        }
                    }
                    Some(ParadoxList::Entries(entries)) => {
                        for entry in entries {
                            resolve(&mut entry.filename)?;
                        }
                    }
                    None => {}
                }
                &mut p.filename
            }
            _ => return Ok(()),
        };
        if let Some(path) = filename {
            resolve(path)?;
        }
        Ok(())
    }
}
