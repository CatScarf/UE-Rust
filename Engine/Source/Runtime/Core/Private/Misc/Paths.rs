use std::path::{Path, PathBuf};

#[path = "PackageName.rs"]
mod mounts;
pub use mounts::FContentMounts;
pub struct FPaths;

impl FPaths {
    /// Locate the active UE installation root from env override or sibling templates.
    fn engine_root(content: &Path) -> Result<Option<PathBuf>, String> {
        if let Some(root) = std::env::var_os("UE_ENGINE_DIR").filter(|v| !v.is_empty()) {
            return Ok(Some(PathBuf::from(root)));
        }
        if let Some(templates) = content
            .parent()
            .and_then(Path::parent)
            .filter(|p| p.ends_with("Templates"))
        {
            let root = templates.parent().ok_or("Missing engine root")?;
            return Ok(Some(root.join("Engine")));
        }
        Ok(None)
    }

    /// Check whether a resolved asset file exists on disk with contextual errors.
    fn asset_exists(file: &Path, package: &str) -> Result<bool, String> {
        file.try_exists()
            .map_err(|e| format!("Engine content lookup failed for {package}: {e}"))
    }

    /// Fallback scan across nested engine plugin categories when fast categories miss.
    fn scan_plugin_category(
        plugins: &Path,
        plugin: &str,
        tail: &Path,
        package: &str,
    ) -> Result<Option<PathBuf>, String> {
        if !plugins.is_dir() {
            return Ok(None);
        }
        let entries = std::fs::read_dir(plugins)
            .map_err(|e| format!("Engine plugins read failed for {package}: {e}"))?;
        for entry in entries.flatten() {
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                let candidate = entry.path().join(plugin).join(tail);
                if Self::asset_exists(&candidate, package)? {
                    return Ok(Some(candidate));
                }
            }
        }
        Ok(None)
    }

    /// Search direct, fast-category, and nested engine plugin folders for an asset file.
    fn plugin_asset(
        root: &Path,
        plugin: &str,
        relative: &str,
        package: &str,
    ) -> Result<Option<PathBuf>, String> {
        let plugins = root.join("Plugins");
        let tail = PathBuf::from("Content")
            .join(relative)
            .with_extension("uasset");
        let direct = plugins.join(plugin).join(&tail);
        if Self::asset_exists(&direct, package)? {
            return Ok(Some(direct));
        }
        let fast = [
            "FX",
            "2D",
            "Runtime",
            "Animation",
            "Experimental",
            "Editor",
            "Media",
        ];
        for category in fast {
            let candidate = plugins.join(category).join(plugin).join(&tail);
            if Self::asset_exists(&candidate, package)? {
                return Ok(Some(candidate));
            }
        }
        Self::scan_plugin_category(&plugins, plugin, &tail, package)
    }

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
        let (plugin, relative) = if let Some(path) = package.strip_prefix("/Engine/") {
            (None, path)
        } else if let Some((plugin, path)) =
            package.strip_prefix('/').and_then(|p| p.split_once('/'))
        {
            if !plugin.is_empty()
                && plugin
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
            {
                (Some(plugin), path)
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
        let Some(root) = Self::engine_root(content)? else {
            return Ok(None);
        };
        if let Some(plugin) = plugin {
            return Self::plugin_asset(&root, plugin, relative, package);
        }
        let file = root.join("Content").join(relative).with_extension("uasset");
        Self::asset_exists(&file, package).map(|found| found.then_some(file))
    }
}
