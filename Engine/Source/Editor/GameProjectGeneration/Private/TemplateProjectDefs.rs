use std::path::{Path, PathBuf};
use ue_core::config::FConfigFile;

#[derive(Default)]
pub struct UTemplateProjectDefs {
    content: PathBuf,
    packs: Vec<(String, PathBuf)>,
}

impl UTemplateProjectDefs {
    /// Read project content and the template's declared shared content roots.
    pub fn read(content: &Path) -> Result<Self, String> {
        let mut result = Self {
            content: content.to_owned(),
            packs: Vec::new(),
        };
        let parent = content
            .parent()
            .ok_or("Content directory has no project parent")?;
        let defs = parent.join("Config/TemplateDefs.ini");
        if !defs
            .try_exists()
            .map_err(|e| format!("Template lookup failed: {e}"))?
        {
            return Ok(result);
        }
        let ini =
            FConfigFile::read(&defs).map_err(|e| format!("Template configuration failed: {e}"))?;
        let resources = parent
            .parent()
            .ok_or("Missing template root")?
            .join("TemplateResources");
        for entry in ini.repeated(
            "/Script/GameProjectGeneration.TemplateProjectDefs",
            "SharedContentPacks",
        ) {
            let (mount, levels) =
                Self::pack(entry).map_err(|e| format!("Invalid content pack {entry}: {e}"))?;
            for level in levels {
                let folder = resources.join(level).join(mount).join("Content");
                result.packs.push((mount.to_string(), folder));
            }
        }
        Ok(result)
    }

    /// Reject absolute, empty and parent components in imported package paths.
    fn component(s: &str) -> bool {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ' '))
    }

    /// Read one mount and its list of detail levels from TemplateDefs.ini.
    pub fn pack(entry: &str) -> Result<(&str, Vec<&str>), String> {
        let value = |key: &str| entry.split_once(key).map(|(_, s)| s.trim_start());
        let mount = value("MountName=")
            .and_then(|s| s.strip_prefix('"'))
            .and_then(|s| s.split_once('"'))
            .map(|(name, _)| name)
            .filter(|s| Self::component(s))
            .ok_or("Missing or invalid mount name")?;
        let list = value("DetailLevels=")
            .and_then(|s| s.strip_prefix('('))
            .and_then(|s| s.split_once(')'))
            .map(|(s, _)| s)
            .ok_or("Missing detail levels")?;
        let levels: Vec<_> = list
            .split(',')
            .map(|s| s.trim().trim_matches('"'))
            .collect();
        if !levels.iter().all(|s| Self::component(s)) {
            return Err("Invalid detail level".into());
        }
        Ok((mount, levels))
    }

    /// Resolve a /Game reference with project-local assets taking precedence.
    pub fn resolve(&self, package: &str) -> Result<Option<PathBuf>, String> {
        if let Some(relative) = package.strip_prefix("/Engine/") {
            if !relative.split('/').all(Self::component) {
                return Err(format!("Invalid engine package {package}"));
            }
            let Some(templates) = self
                .content
                .parent()
                .and_then(Path::parent)
                .filter(|p| p.ends_with("Templates"))
            else {
                return Ok(None);
            };
            let engine = templates
                .parent()
                .ok_or("Missing engine root")?
                .join("Engine/Content");
            let file = engine.join(relative).with_extension("uasset");
            return file
                .try_exists()
                .map(|found| found.then_some(file))
                .map_err(|e| format!("Engine content lookup failed: {e}"));
        }
        let Some(relative) = package.strip_prefix("/Game/") else {
            return Ok(None);
        };
        if !relative.split('/').all(Self::component) {
            return Err(format!("Invalid package {package}"));
        }
        let file = self.content.join(relative).with_extension("uasset");
        if file
            .try_exists()
            .map_err(|e| format!("{} lookup failed: {e}", file.display()))?
        {
            return Ok(Some(file));
        }
        if let Some((mount, tail)) = relative.split_once('/') {
            for (_, folder) in self.packs.iter().filter(|(m, _)| m == mount) {
                let path = folder.join(tail).with_extension("uasset");
                if path
                    .try_exists()
                    .map_err(|e| format!("{} lookup failed: {e}", path.display()))?
                {
                    return Ok(Some(path));
                }
            }
        }
        Ok(None)
    }
}
