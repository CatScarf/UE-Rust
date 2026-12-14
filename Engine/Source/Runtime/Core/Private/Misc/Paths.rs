use std::path::{Path, PathBuf};

#[path = "PackageName.rs"]
mod mounts;
pub use mounts::FContentMounts;
pub struct FPaths;

impl FPaths {
    /// Prefer project packages before consulting shared resources declared by a template.
    pub fn game_asset(content: &Path, package: &str) -> Result<PathBuf, String> {
        let relative = package
            .strip_prefix("/Game/")
            .ok_or_else(|| format!("Invalid project mount {package}"))?;
        if relative
            .split('/')
            .any(|p| p.is_empty() || p.contains(['.', ':', '\\']))
        {
            return Err(format!("Invalid game package {package}"));
        }
        let local = content.join(relative).with_extension("uasset");
        if local
            .try_exists()
            .map_err(|e| format!("Lookup {}: {e}", local.display()))?
        {
            return Ok(local);
        }
        let mounts =
            FContentMounts::read(content).map_err(|e| format!("Resolve content {package}: {e}"))?;
        Ok(mounts
            .resolve(package)
            .map_err(|e| format!("Resolve shared package: {e}"))?
            .unwrap_or(local))
    }

    /// Resolve an engine content file under an explicit mount or a sibling template installation.
    pub fn engine_asset(content: &Path, package: &str) -> Result<Option<PathBuf>, String> {
        let (folder, relative) = if let Some(path) = package.strip_prefix("/Engine/") {
            (PathBuf::from("Content"), path)
        } else if let Some((plugin, path)) =
            package.strip_prefix('/').and_then(|p| p.split_once('/'))
        {
            if !plugin.is_empty()
                && plugin
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
            {
                (
                    PathBuf::from("Plugins/FX").join(plugin).join("Content"),
                    path,
                )
            } else {
                return Err(format!("Invalid plugin package {package}"));
            }
        } else {
            return Ok(None);
        };
        if !relative.split('/').all(|s| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ' '))
        }) {
            return Err(format!("Invalid engine package {package}"));
        }
        let root = if let Some(root) = std::env::var_os("UE_ENGINE_DIR").filter(|v| !v.is_empty()) {
            PathBuf::from(root)
        } else if let Some(templates) = content
            .parent()
            .and_then(Path::parent)
            .filter(|p| p.ends_with("Templates"))
        {
            templates
                .parent()
                .ok_or("Missing engine root")?
                .join("Engine")
        } else {
            return Ok(None);
        };
        let file = root.join(folder).join(relative).with_extension("uasset");
        file.try_exists()
            .map(|found| found.then_some(file))
            .map_err(|e| format!("Engine content lookup failed for {package}: {e}"))
    }
}
