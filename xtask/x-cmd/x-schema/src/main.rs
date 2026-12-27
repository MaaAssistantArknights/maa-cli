//! Regenerates editor schemas from the configuration and task parameter types.

use anyhow::{Context, Result};

fn main() -> Result<()> {
    x_lib::group::finish_prepare();
    let dir = x_lib::workspace::root().join("crates/maa-cli/schemas");
    std::fs::create_dir_all(dir.join("v2"))?;
    for (name, schema) in maa_config::schemas() {
        let path = dir.join(name);
        let mut json = serde_json::to_vec_pretty(&schema)?;
        json.push(b'\n');
        maa_atomic_fs::write(&path, json)
            .with_context(|| format!("Failed to write {}", path.display()))?;
    }
    Ok(())
}
