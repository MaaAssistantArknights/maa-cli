//! The installed files that a run uses.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use log::{debug, warn};

use crate::{
    context::AppContext,
    installer::{self, core_files::CoreFiles, resource::MaaResource},
};

/// The installed files, which stay on disk until this is dropped.
pub struct Files {
    pub core: CoreFiles,
    pub maa_resource: Option<MaaResource>,
    /// The `resource` directories, later ones override earlier ones.
    pub resources: Vec<PathBuf>,
}

impl Files {
    /// Finds the installed files.
    ///
    /// Update the resources first, because the update may create the directories.
    pub fn find(app: &AppContext, user_resource: bool) -> Result<Self> {
        let dirs = app.dirs();
        let core = CoreFiles::find(dirs)?;
        let maa_resource = installer::resource::installed(app)?;

        let mut resources = Vec::new();
        if let Some(resource_dir) = core.resource() {
            debug!("Found resource directory: {}", resource_dir.display());
            resources.push(resource_dir.to_owned());
        } else {
            warn!("Resource directory not found!")
        }
        if let Some(maa_resource) = &maa_resource {
            push_resource(&mut resources, maa_resource.root().join("resource"));
        }
        push_resource(&mut resources, dirs.hot_update_resource());
        if user_resource {
            push_resource(&mut resources, dirs.config().join("resource"));
        }

        Ok(Self {
            core,
            maa_resource,
            resources,
        })
    }
}

pub(crate) fn migrate_legacy_tasks_json(resource_dir: &Path, hot_update_root: &Path) -> Result<()> {
    if !resource_dir.starts_with(hot_update_root) {
        return Ok(());
    }

    let old = resource_dir.join("tasks.json");
    if !old.is_file() {
        return Ok(());
    }

    let new_dir = resource_dir.join("tasks");
    let new = new_dir.join("tasks.json");
    if new.exists() {
        return Ok(());
    }

    if !new_dir.exists() {
        fs::create_dir_all(&new_dir)?;
    } else if !new_dir.is_dir() {
        bail!("Expected {} to be a directory", new_dir.display());
    }

    maa_atomic_fs::copy(&old, &new)
        .with_context(|| format!("Failed to copy {} to {}", old.display(), new.display()))?;

    Ok(())
}

fn push_resource(resource_dirs: &mut Vec<PathBuf>, dir: impl Into<PathBuf>) -> &mut Vec<PathBuf> {
    let dir = dir.into();
    if dir.exists() {
        resource_dirs.push(dir);
    } else {
        warn!("Resource directory {} not found, ignoring", dir.display(),);
    }

    resource_dirs
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::env::temp_dir;

    use maa_dirs::Ensure;

    use super::*;

    #[test]
    fn selected_source_loads_hot_update_overlay() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        for path in [
            "data/resource",
            "data/MaaResource/resource",
            "data/MirrorChyan/MaaResource/snapshot-a/resource",
            "cache/resource",
            "config/resource",
        ] {
            fs::create_dir_all(root.join(path))?;
        }
        fs::write(
            root.join("data/MirrorChyan/MaaResource/current.json"),
            r#""snapshot-a""#,
        )?;
        for (source, selected) in [
            (
                "type = 'mirrorchyan'\ncdk = false",
                "data/MirrorChyan/MaaResource/snapshot-a/resource",
            ),
            ("type = 'git'", "data/MaaResource/resource"),
        ] {
            fs::write(
                root.join("config/cli.toml"),
                format!("[resource.source]\n{source}"),
            )?;
            let files = Files::find(&AppContext::for_test_at(root), true)?;
            assert_eq!(files.resources, [
                root.join("data/resource"),
                root.join(selected),
                root.join("cache/resource"),
                root.join("config/resource"),
            ]);
        }
        Ok(())
    }

    #[test]
    fn test_push_resource() {
        let test_root = temp_dir().join("push_resource");

        let resource_dir = test_root.join("resource");
        let unexists_resource_dir = test_root.join("unexists_resource");

        resource_dir.ensure().unwrap();

        assert_eq!(
            push_resource(&mut Vec::new(), resource_dir.clone()),
            std::slice::from_ref(&resource_dir)
        );

        assert_eq!(
            push_resource(&mut Vec::new(), unexists_resource_dir.clone()),
            &Vec::<PathBuf>::new()
        );

        fs::remove_dir_all(test_root).unwrap();
    }

    #[test]
    fn migrate_legacy_tasks_json_for_hot_update_resource() {
        let test_root = temp_dir().join("migrate_legacy_tasks_json_for_hot_update_resource");
        let hot_update_root = test_root.join("hot_update");
        let resource_dir = hot_update_root.join("resource");
        let old_tasks_json = resource_dir.join("tasks.json");
        let new_tasks_json = resource_dir.join("tasks").join("tasks.json");

        resource_dir.ensure().unwrap();
        fs::write(&old_tasks_json, r#"{"foo":"bar"}"#).unwrap();

        super::migrate_legacy_tasks_json(&resource_dir, &hot_update_root).unwrap();

        assert_eq!(
            fs::read_to_string(&new_tasks_json).unwrap(),
            r#"{"foo":"bar"}"#
        );

        fs::remove_dir_all(test_root).unwrap();
    }

    #[test]
    fn migrate_legacy_tasks_json_is_noop_without_legacy_file() {
        let test_root = temp_dir().join("migrate_legacy_tasks_json_is_noop_without_legacy_file");
        let hot_update_root = test_root.join("hot_update");
        let resource_dir = hot_update_root.join("resource");
        let new_tasks_json = resource_dir.join("tasks").join("tasks.json");

        resource_dir.ensure().unwrap();

        super::migrate_legacy_tasks_json(&resource_dir, &hot_update_root).unwrap();

        assert!(!new_tasks_json.exists());

        fs::remove_dir_all(test_root).unwrap();
    }

    #[test]
    fn migrate_legacy_tasks_json_preserves_existing_new_file() {
        let test_root = temp_dir().join("migrate_legacy_tasks_json_preserves_existing_new_file");
        let hot_update_root = test_root.join("hot_update");
        let resource_dir = hot_update_root.join("resource");
        let old_tasks_json = resource_dir.join("tasks.json");
        let new_tasks_json = resource_dir.join("tasks").join("tasks.json");

        resource_dir.join("tasks").ensure().unwrap();
        fs::write(&old_tasks_json, r#"{"foo":"old"}"#).unwrap();
        fs::write(&new_tasks_json, r#"{"foo":"new"}"#).unwrap();

        super::migrate_legacy_tasks_json(&resource_dir, &hot_update_root).unwrap();

        assert_eq!(
            fs::read_to_string(&new_tasks_json).unwrap(),
            r#"{"foo":"new"}"#
        );

        fs::remove_dir_all(test_root).unwrap();
    }

    #[test]
    fn migrate_legacy_tasks_json_for_nested_hot_update_resource() {
        let test_root = temp_dir().join("migrate_legacy_tasks_json_for_nested_hot_update_resource");
        let hot_update_root = test_root.join("hot_update");
        let resource_dir = hot_update_root
            .join("resource")
            .join("global")
            .join("YoStarJP")
            .join("resource");
        let old_tasks_json = resource_dir.join("tasks.json");
        let new_tasks_json = resource_dir.join("tasks").join("tasks.json");

        resource_dir.ensure().unwrap();
        fs::write(&old_tasks_json, r#"{"foo":{"bar":1}}"#).unwrap();

        super::migrate_legacy_tasks_json(&resource_dir, &hot_update_root).unwrap();

        assert_eq!(
            fs::read_to_string(&new_tasks_json).unwrap(),
            r#"{"foo":{"bar":1}}"#
        );

        fs::remove_dir_all(test_root).unwrap();
    }

    #[test]
    fn migrate_legacy_tasks_json_reports_invalid_target_dir() {
        let test_root = temp_dir().join("migrate_legacy_tasks_json_reports_invalid_target_dir");
        let hot_update_root = test_root.join("hot_update");
        let resource_dir = hot_update_root.join("resource");
        let old_tasks_json = resource_dir.join("tasks.json");
        let new_tasks_dir = resource_dir.join("tasks");

        resource_dir.ensure().unwrap();
        fs::write(&old_tasks_json, r#"{"foo":"bar"}"#).unwrap();
        fs::write(&new_tasks_dir, "not a directory").unwrap();

        let err = super::migrate_legacy_tasks_json(&resource_dir, &hot_update_root)
            .expect_err("migration should fail when target parent is a file");

        assert_eq!(
            err.to_string(),
            format!("Expected {} to be a directory", new_tasks_dir.display())
        );

        fs::remove_dir_all(test_root).unwrap();
    }

    #[test]
    fn migrate_legacy_tasks_json_ignores_non_hot_update_resource() {
        let test_root = temp_dir().join("migrate_legacy_tasks_json_ignores_non_hot_update");
        let hot_update_root = test_root.join("hot_update");
        let resource_dir = test_root.join("resource");
        let old_tasks_json = resource_dir.join("tasks.json");
        let new_tasks_json = resource_dir.join("tasks").join("tasks.json");

        resource_dir.ensure().unwrap();
        fs::write(&old_tasks_json, r#"{"foo":"bar"}"#).unwrap();

        super::migrate_legacy_tasks_json(&resource_dir, &hot_update_root).unwrap();

        assert!(!new_tasks_json.exists());

        fs::remove_dir_all(test_root).unwrap();
    }
}
