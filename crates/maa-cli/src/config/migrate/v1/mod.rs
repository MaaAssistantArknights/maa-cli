//! Migration of the files of config v1 to config v2.
//!
//! Each file is converted on its own and the original is kept. A file is not written if the result
//! would do something else than before.

mod condition;
mod profile;
mod task;

use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use maa_dirs::Ensure;
use serde_json::Value;
pub(super) use task::convert as convert_task;

use crate::config::{Filetype, FromFile, find_config_file};

/// Migrates a profile.
pub(crate) fn profile(input: &Path, output: &Path) -> Result<()> {
    migrate(input, output, profile::convert)
}

/// Migrates a task file.
pub(crate) fn task(input: &Path, output: &Path) -> Result<()> {
    migrate(input, output, task::convert)
}

/// Converts a file and prints what the user has to check.
///
/// `convert` adds the latter to its second argument.
fn migrate(
    input: &Path,
    output: &Path,
    convert: fn(Value, &mut Vec<String>) -> Result<Value>,
) -> Result<()> {
    let format = Filetype::parse_filetype(output)
        .with_context(|| format!("Unsupported output format for {}", output.display()))?;
    if let Some(existing) = find_config_file(output) {
        bail!(
            "{} exists, and maa-cli finds only one of the files with the same name. Use another \
             name for the new file",
            existing.display()
        );
    }
    let context = || format!("Failed to migrate {}", input.display());
    let value = Value::from_file(input).with_context(context)?;
    ensure!(
        value.get("version").is_none_or(|version| *version == 1),
        "{} does not use config v1",
        input.display()
    );
    let mut notes = Vec::new();
    let value = convert(value, &mut notes).with_context(context)?;

    if let Some(dir) = output.parent() {
        dir.ensure()?;
    }
    maa_atomic_fs::create_new_with(output, |file| format.write_to(file, &value))
        .with_context(|| format!("Failed to write {}", output.display()))?;

    eprintln!("Created {}", output.display());
    print_notes(&notes);
    Ok(())
}

/// Prints what the user has to check.
pub(super) fn print_notes(notes: &[String]) {
    if !notes.is_empty() {
        eprintln!("Please check:");
    }
    for note in notes {
        eprintln!("  - {note}");
    }
}
