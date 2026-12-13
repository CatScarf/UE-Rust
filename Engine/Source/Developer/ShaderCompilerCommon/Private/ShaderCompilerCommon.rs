use std::{
    fs,
    path::{Path, PathBuf},
};

/// Map an engine shader virtual path into the project shader tree.
pub fn resolve(root: &Path, virtual_path: &str) -> Result<PathBuf, String> {
    let relative = virtual_path
        .strip_prefix("/Engine/")
        .ok_or_else(|| format!("Unknown shader root {virtual_path}"))?;
    if relative
        .split('/')
        .any(|p| p.is_empty() || p == ".." || p.contains(['\\', ':']))
    {
        return Err(format!("Invalid shader path {virtual_path}"));
    }
    Ok(root.join("Engine/Shaders").join(relative))
}

/// Check a compiled shader and every declared input for incremental builds.
pub fn stale(output: &Path, inputs: &[&Path]) -> Result<bool, String> {
    let stamp = |p: &Path| {
        fs::metadata(p)
            .and_then(|m| m.modified())
            .map_err(|e| format!("Failed to stat {}: {e}", p.display()))
    };
    if !output.is_file() {
        return Ok(true);
    }
    let built = stamp(output).map_err(|e| format!("Shader output check failed: {e}"))?;
    for input in inputs {
        if stamp(input).map_err(|e| format!("Shader dependency check failed: {e}"))? > built {
            return Ok(true);
        }
    }
    Ok(false)
}
