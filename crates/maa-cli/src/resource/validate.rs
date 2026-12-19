use std::{fs, io::ErrorKind, path::Path};

use anyhow::{Context, Result, bail, ensure};
use gix::bstr::ByteSlice;
use serde::Deserialize;

/// Apply the same traversal, reserved name and filesystem alias checks to both sources.
pub(super) fn component(name: &[u8]) -> Result<&str> {
    let name = gix::validate::path::component(name.as_bstr(), None, Default::default())?;
    Ok(name.to_str()?)
}

pub(super) fn git(resource: &Path, require_full: bool) -> Result<Option<String>> {
    ensure!(
        resource.read_dir()?.next().transpose()?.is_some(),
        "Empty Git resource tree"
    );
    #[derive(Deserialize)]
    struct Version {
        last_updated: String,
    }
    let version: Version = match fs::read(resource.join("version.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes).context("Invalid resource/version.json")?,
        Err(e) if !require_full && e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if version.last_updated.trim().is_empty() {
        bail!("Missing resource version");
    }
    if require_full {
        full(resource, &version.last_updated)?;
    }
    Ok(Some(version.last_updated))
}

pub(super) fn full(resource: &Path, version: &str) -> Result<()> {
    fn read_json(path: &Path) -> Result<serde_json::Value> {
        let bytes = fs::read(path).with_context(|| format!("Failed to read {}", path.display()))?;
        serde_json::from_slice(&bytes)
            .with_context(|| format!("Failed to parse JSON in {}", path.display()))
    }

    fn validate_task_file(path: &Path) -> Result<()> {
        let value = read_json(path)?;
        if !value.as_object().is_some_and(|tasks| {
            !tasks.is_empty() && tasks.values().all(serde_json::Value::is_object)
        }) {
            bail!("Invalid task data in {}", path.display());
        }
        Ok(())
    }

    fn validate_task_tree(path: &Path) -> Result<usize> {
        let mut count = 0;
        let entries = fs::read_dir(path)
            .with_context(|| format!("Failed to read task directory {}", path.display()))?;
        for entry in entries {
            let path = entry
                .with_context(|| format!("Failed to read entry in {}", path.display()))?
                .path();
            if path.is_dir() {
                count += validate_task_tree(&path)?;
            } else if path.extension().is_some_and(|ext| ext == "json") {
                validate_task_file(&path)?;
                count += 1;
            }
        }
        Ok(count)
    }

    fn has_template(path: &Path) -> Result<bool> {
        let entries = fs::read_dir(path)
            .with_context(|| format!("Failed to read template directory {}", path.display()))?;
        for entry in entries {
            let path = entry
                .with_context(|| format!("Failed to read entry in {}", path.display()))?
                .path();
            if path.is_dir() {
                if has_template(&path)? {
                    return Ok(true);
                }
            } else if path.extension().is_some_and(|ext| ext == "png") {
                let metadata = fs::metadata(&path)
                    .with_context(|| format!("Failed to read metadata for {}", path.display()))?;
                if metadata.len() > 0 {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    let version_path = resource.join("version.json");
    let metadata = read_json(&version_path)?;
    let actual = metadata
        .get("last_updated")
        .and_then(|value| value.as_str())
        .with_context(|| format!("Missing last_updated in {}", version_path.display()))?;
    if actual != version {
        bail!(
            "Resource version mismatch in {}: expected {version:?}, found {actual:?}",
            version_path.display()
        );
    }
    // MaaResource overlays the basic resources and may use split hotfix task files.
    if resource.join("tasks.json").is_file() {
        validate_task_file(&resource.join("tasks.json"))?;
    } else if validate_task_tree(&resource.join("tasks"))? == 0 {
        bail!("No task JSON files in {}", resource.join("tasks").display());
    }
    let templates = resource.join("template");
    if !has_template(&templates)? {
        bail!("No non-empty PNG templates in {}", templates.display());
    }
    let stages = resource.join("stages.json");
    if !read_json(&stages)?
        .as_array()
        .is_some_and(|items| !items.is_empty() && items.iter().all(serde_json::Value::is_object))
    {
        bail!("Invalid stage data in {}", stages.display());
    }
    for name in [
        "battle_data.json",
        "infrast.json",
        "recruitment.json",
        "item_index.json",
    ] {
        let path = resource.join(name);
        if !read_json(&path)?
            .as_object()
            .is_some_and(|object| !object.is_empty())
        {
            bail!("Expected a non-empty JSON object in {}", path.display());
        }
    }
    Ok(())
}
