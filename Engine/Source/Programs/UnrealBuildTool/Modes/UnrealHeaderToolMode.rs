use crate::Outcome;
use std::{fs, path::Path};
use ue_engine::AActor;

/// Describe the reflected actor layout for this compiler and target.
pub fn metadata() -> serde_json::Value {
    let properties: Vec<_> = AActor::PROPERTIES
        .iter()
        .map(|p| {
            serde_json::json!({
                "name":p.name,"type":p.rust_type,"offset":p.offset,"size":p.size
            })
        })
        .collect();
    serde_json::json!({"name":AActor::TYPE_NAME,"size":size_of::<AActor>(),"properties":properties})
}

/// Emit type metadata for build tools outside the source tree.
pub fn generate(root: &Path) -> Outcome<()> {
    let dir = root.join("Intermediate/Build/Reflection");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create {}: {e}", dir.display()))?;
    let path = dir.join(format!("{}.json", AActor::TYPE_NAME));
    let bytes = serde_json::to_vec_pretty(&metadata())
        .map_err(|e| format!("Failed to encode reflected type: {e}"))?;
    fs::write(&path, bytes).map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
    eprintln!("Generated {}", path.display());
    Ok(())
}
