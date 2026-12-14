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
    /// Resolve the world override, configured map prefix or global client mode in priority order.
    pub fn class_for_map(
        config: &FConfigFile,
        world: &crate::UWorld,
    ) -> Result<FGameClass, String> {
        if let Some(class) = &world.settings.default_game_mode {
            return Ok(class.clone());
        }
        const SECTION: &str = "/Script/EngineSettings.GameMapsSettings";
        if let Some(map) = world.map_name.as_deref() {
            let name = map
                .strip_prefix("UEDPIE_")
                .and_then(|s| s.split_once('_'))
                .filter(|(id, _)| id.parse::<u32>().is_ok())
                .map_or(map, |(_, name)| name);
            for entry in config.repeated(SECTION, "GameModeMapPrefixes") {
                let member = |key: &str| {
                    entry
                        .trim_matches(['(', ')'])
                        .split(',')
                        .filter_map(|s| s.split_once('='))
                        .find(|(k, _)| k.trim().eq_ignore_ascii_case(key))
                        .map(|(_, v)| v.trim().trim_matches('"'))
                };
                if let Some(prefix) = member("Name")
                    && !prefix.is_empty()
                    && name
                        .get(..prefix.len())
                        .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
                    && let Some(path) = member("GameMode").filter(|s| !s.is_empty() && *s != "None")
                {
                    return FGameClass::parse(path)
                        .map_err(|e| format!("Map prefix {prefix}: {e}"));
                }
            }
        }
        let path = config
            .values(SECTION, "GlobalDefaultGameMode")
            .last()
            .copied()
            .ok_or("No GlobalDefaultGameMode configured")?;
        FGameClass::parse(path).map_err(|e| format!("Game mode {path}: {e}"))
    }

    /// Resolve the project-wide class for tools without a loaded map.
    pub fn load(content: &Path, config: &FConfigFile) -> Result<Self, String> {
        Self::for_world(content, config, &crate::UWorld::default())
            .map_err(|e| format!("Project game mode: {e}"))
    }

    /// Load the selected generated class and its controller and pawn defaults.
    pub fn for_world(
        content: &Path,
        config: &FConfigFile,
        world: &crate::UWorld,
    ) -> Result<Self, String> {
        let class =
            Self::class_for_map(config, world).map_err(|e| format!("Choose game class: {e}"))?;
        let (bytes, package, owner) = class
            .load(content)
            .map_err(|e| format!("Game mode {}: {e}", class.name))?;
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
