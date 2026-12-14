use core_uobject::{package::FPackage, property::FPropertyTag};
use std::path::{Component, Path, PathBuf};
use ue_core::config::FConfigFile;

#[derive(Debug, Clone)]
pub struct FGameClass {
    pub package: String,
    pub name: String,
}

impl FGameClass {
    /// Split a soft class path into its package and generated class names.
    pub fn parse(path: &str) -> Result<Self, String> {
        let path = path.trim_matches('"');
        let (package, name) = path
            .rsplit_once('.')
            .ok_or_else(|| format!("Expected a class path, got {path}"))?;
        if name.is_empty() || name.contains(['/', ':', '\\']) {
            return Err(format!("Invalid class {path}"));
        }
        Ok(Self {
            package: package.into(),
            name: name.into(),
        })
    }

    /// Translate game class packages without allowing paths outside the mounted content.
    pub fn file(&self, content: &Path) -> Result<PathBuf, String> {
        let relative = self
            .package
            .strip_prefix("/Game/")
            .ok_or_else(|| format!("Unsupported game class mount {}", self.package))?;
        if relative.is_empty()
            || relative.contains(['.', '\\', ':'])
            || !Path::new(relative)
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(format!("Invalid game package {}", self.package));
        }
        Ok(content.join(relative).with_extension("uasset"))
    }

    /// Open a generated class with its owning package and script storage.
    pub fn load(&self, content: &Path) -> Result<(Vec<u8>, FPackage, i32), String> {
        let file = self.file(content).map_err(|e| format!("Class path: {e}"))?;
        let bytes = std::fs::read(&file).map_err(|e| format!("Read {}: {e}", file.display()))?;
        let package =
            FPackage::read(&bytes).map_err(|e| format!("Class tables {}: {e}", self.name))?;
        let id = self
            .index(&package)
            .map_err(|e| format!("Class index: {e}"))?;
        Ok((bytes, package, id))
    }

    /// Locate a generated class by its fully resolved top-level object name.
    pub fn index(&self, package: &FPackage) -> Result<i32, String> {
        for (i, e) in package.exports.iter().enumerate() {
            if e.outer == 0
                && e.name.eq_ignore_ascii_case(&self.name)
                && package
                    .object(e.class)
                    .map_err(|err| format!("Class of {}: {err}", self.name))?
                    == "BlueprintGeneratedClass"
            {
                return i32::try_from(i + 1).map_err(|err| format!("Generated class index: {err}"));
            }
        }
        Err(format!(
            "Missing generated class {}.{}",
            self.package, self.name
        ))
    }
}

#[derive(Debug)]
pub struct AGameModeBase {
    pub class: FGameClass,
    pub player_controller_class: FGameClass,
    pub default_pawn_class: FGameClass,
}

impl AGameModeBase {
    /// Load the configured client game mode and resolve its serialized class defaults.
    pub fn load(content: &Path, config: &FConfigFile) -> Result<Self, String> {
        let path = config
            .values(
                "/Script/EngineSettings.GameMapsSettings",
                "GlobalDefaultGameMode",
            )
            .last()
            .copied()
            .ok_or("No GlobalDefaultGameMode configured")?;
        let class = FGameClass::parse(path).map_err(|e| format!("Game mode {path}: {e}"))?;
        let file = class
            .file(content)
            .map_err(|e| format!("Game mode path: {e}"))?;
        let bytes = std::fs::read(&file).map_err(|e| format!("Read {}: {e}", file.display()))?;
        let package = FPackage::read(&bytes).map_err(|e| format!("Game mode tables: {e}"))?;
        let owner = class
            .index(&package)
            .map_err(|e| format!("Game mode export: {e}"))?;
        let default = format!("Default__{}", class.name);
        let export = package
            .exports
            .iter()
            .find(|e| e.outer == 0 && e.class == owner && e.name.eq_ignore_ascii_case(&default))
            .ok_or_else(|| format!("Missing {default}"))?;
        let fields = FPropertyTag::read(&bytes, &package, export)
            .map_err(|e| format!("Read {default}: {e}"))?;
        let resolve = |key: &str| -> Result<FGameClass, String> {
            let field = fields
                .iter()
                .find(|f| f.name == key)
                .ok_or_else(|| format!("Missing explicit {key} on {default}"))?;
            let id = field
                .object_index()
                .map_err(|e| format!("{key} reference: {e}"))?;
            let path = package
                .imported_package(id)
                .map_err(|e| format!("Import for {key}: {e}"))?
                .ok_or_else(|| format!("Null {key}"))?;
            let name = package.object(id).map_err(|e| format!("{key} name: {e}"))?;
            Ok(FGameClass {
                package: path.into(),
                name: name.into(),
            })
        };
        Ok(Self {
            class,
            player_controller_class: resolve("PlayerControllerClass")
                .map_err(|e| format!("Controller: {e}"))?,
            default_pawn_class: resolve("DefaultPawnClass").map_err(|e| format!("Pawn: {e}"))?,
        })
    }
}
