//! Welcome and update notices and links to the migration guide.

use std::{
    fs,
    io::{
        self,
        ErrorKind::{InvalidData, NotFound},
        IsTerminal, Write,
    },
};

use maa_dirs::Ensure;
use semver::Version;

use crate::{CLI_VERSION, CLI_VERSION_STR, cleanup, context::AppContext};

/// Shows the notice, and returns whether this is the first run of a new version.
///
/// The version is recorded first, so that a read-only directory does not repeat the notice.
pub fn show(app: &AppContext) -> io::Result<bool> {
    if app.batch() || !io::stdout().is_terminal() || !io::stderr().is_terminal() {
        return Ok(false);
    }

    let dir = app.dirs().state();
    let path = dir.join("last-version");
    let recorded = match fs::read_to_string(&path) {
        Ok(version) => version,
        Err(error) if matches!(error.kind(), NotFound | InvalidData) => String::new(),
        Err(error) => return Err(error),
    };
    let notice = version_notice(&recorded, &CLI_VERSION);
    if matches!(notice, Notice::Skip) {
        return Ok(false);
    }

    dir.ensure()?;
    maa_fs::atomic::write(path, CLI_VERSION_STR)?;
    if let Notice::Show(text) = notice {
        writeln!(io::stderr(), "{text}")?;
    }
    if !cleanup::old_install_paths(app.dirs()).is_empty() {
        writeln!(
            io::stderr(),
            "Found files from maa-cli 0.7. Run `maa cleanup` when you no longer need them."
        )?;
    }
    Ok(true)
}

/// Links to the instructions for migrating v1 configuration files.
pub fn migration_guide() -> String {
    let docs = docs_url(&CLI_VERSION);
    format!("{docs}/09-migration.md#migrate-v1-files")
}

#[cfg_attr(test, derive(Debug, PartialEq))]
enum Notice {
    Skip,
    Silent,
    Show(String),
}

fn version_notice(recorded: &str, current: &Version) -> Notice {
    let Ok(previous) = Version::parse(recorded.trim()) else {
        let docs = docs_url(current);
        return Notice::Show(format!(
            "Welcome to maa-cli!\n\
             Quickstart: {docs}/02-quickstart.md\n\
             Upgrading from 0.7? See {docs}/09-migration.md"
        ));
    };
    if !previous.cmp_precedence(current).is_lt() {
        return Notice::Skip;
    }
    let (from_major, from_minor) = (previous.major, previous.minor);
    let (to_major, to_minor) = (current.major, current.minor);
    if (from_major, from_minor) == (to_major, to_minor) || current.pre.starts_with("nightly.") {
        return Notice::Silent;
    }
    let repo = env!("CARGO_PKG_REPOSITORY");
    Notice::Show(format!(
        "maa-cli has been updated from {from_major}.{from_minor} to {to_major}.{to_minor}.\n\
         See what's new: {repo}/releases/tag/v{current}"
    ))
}

fn docs_url(version: &Version) -> String {
    let tag = if version.pre.starts_with("nightly.") {
        "nightly".to_owned()
    } else {
        format!("v{version}")
    };
    format!("{}/blob/{tag}/docs/en-US", env!("CARGO_PKG_REPOSITORY"))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::{Notice::*, version_notice};

    #[test]
    fn version_notices() {
        let welcome = |tag: &str| {
            let docs =
                format!("https://github.com/MaaAssistantArknights/maa-cli/blob/{tag}/docs/en-US");
            Show(format!(
                "Welcome to maa-cli!\nQuickstart: {docs}/02-quickstart.md\n\
                 Upgrading from 0.7? See {docs}/09-migration.md"
            ))
        };
        let nightly = "0.9.0-nightly.100+sha.abc";
        let update = Show(
            "maa-cli has been updated from 0.8 to 0.9.\n\
             See what's new: https://github.com/MaaAssistantArknights/maa-cli/releases/tag/v0.9.0"
                .to_owned(),
        );
        for (recorded, current, expected) in [
            ("", "0.8.0", welcome("v0.8.0")),
            ("invalid", "0.8.0-beta.2", welcome("v0.8.0-beta.2")),
            ("", nightly, welcome("nightly")),
            ("0.8.0", nightly, Silent),
            ("0.8.0-beta.2", "0.8.0", Silent),
            ("0.8.0", "0.8.1", Silent),
            ("0.8.0\n", "0.8.0", Skip),
            ("0.9.0", "0.8.0", Skip),
            ("0.8.1", "0.9.0", update),
        ] {
            let actual = version_notice(recorded, &current.parse().unwrap());
            assert_eq!(actual, expected, "{recorded} -> {current}");
        }
    }
}
