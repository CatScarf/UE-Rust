use core_uobject::{package::FPackage, property::FPropertyTag};
use std::path::{Path, PathBuf};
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
        if !self.package.starts_with("/Game/") {
            return ue_core::paths::FContentMounts::read(content)
                .map_err(|e| format!("Class mounts: {e}"))?
                .resolve(&self.package)
                .map_err(|e| format!("Class {}: {e}", self.name))?
                .ok_or_else(|| format!("Missing class package {}", self.package));
        }
        ue_core::paths::FPaths::game_asset(content, &self.package)
            .map_err(|e| format!("Class {}: {e}", self.name))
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

    /// Resolve an imported or package-local class using its owning object table.
    pub fn reference(&self, package: &FPackage, index: i32) -> Result<Self, String> {
        let path = if index > 0 {
            &self.package
        } else {
            package
                .imported_package(index)
                .map_err(|e| format!("Class import {index}: {e}"))?
                .ok_or("Explicit null class")?
        };
        let name = package
            .object(index)
            .map_err(|e| format!("Class name {index}: {e}"))?;
        Ok(Self {
            package: path.to_owned(),
            name: name.to_owned(),
        })
    }

    /// Visit generated defaults from the selected class toward its native superclass.
    pub fn visit_defaults(
        &self,
        content: &Path,
        mut visit: impl FnMut(&Self, Vec<u8>, FPackage, i32) -> Result<bool, String>,
    ) -> Result<(), String> {
        let mut seen = std::collections::BTreeSet::new();
        let mut current = self.clone();
        while !current.package.starts_with("/Script/") {
            let key = (
                current.package.to_ascii_lowercase(),
                current.name.to_ascii_lowercase(),
            );
            if !seen.insert(key) {
                return Err(format!(
                    "Cyclic class inheritance at {}.{}",
                    current.package, current.name
                ));
            }
            let (bytes, package, owner) = current
                .load(content)
                .map_err(|e| format!("Class {}.{}: {e}", current.package, current.name))?;
            let parent = package.exports[owner as usize - 1].super_index;
            let next = (parent != 0).then(|| current.reference(&package, parent));
            if visit(&current, bytes, package, owner)
                .map_err(|e| format!("Defaults for {}: {e}", current.name))?
            {
                break;
            }
            let Some(parent) = next else { break };
            current = parent.map_err(|e| format!("Parent of {}: {e}", current.name))?;
        }
        Ok(())
    }

    /// Retain the parent-first class chain for script frames and inherited components.
    pub fn hierarchy(
        &self,
        content: &Path,
    ) -> Result<Vec<core_uobject::frame::FGeneratedClassData>, String> {
        let mut layers = Vec::new();
        self.visit_defaults(content, |class, bytes, package, owner| {
            layers.push(core_uobject::frame::FGeneratedClassData {
                bytes,
                package,
                owner,
                package_name: class.package.clone(),
            });
            Ok(false)
        })
        .map_err(|e| format!("Load hierarchy for {}: {e}", self.name))?;
        layers.reverse();
        Ok(layers)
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
    /// Prefer unoccupied player starts over positions requiring a penetration adjustment.
    pub fn choose_player_start(
        &self,
        world: &crate::UWorld,
        movement: &crate::character_movement::UCharacterMovementComponent,
    ) -> Result<ue_core::transform::FTransform, String> {
        let partition = world.partition.as_ref().ok_or("Missing player partition")?;
        let capsule = chaos::FCapsule {
            radius: movement.radius,
            half_height: movement.half_height,
        };
        let mut clear = Vec::new();
        let mut adjusted = Vec::new();
        for start in &partition.capsules {
            let pose = *partition
                .transforms
                .get(start.owner)
                .ok_or_else(|| format!("Missing start transform {}", start.owner))?;
            if partition
                .actors
                .get(start.owner)
                .is_some_and(|a| a.class == "PlayerStartPIE")
            {
                return Ok(pose);
            }
            if world
                .encroaching_blocking_geometry(capsule, pose.translation)
                .is_none()
            {
                clear.push(pose);
            } else if world
                .find_teleport_spot(capsule, pose.translation, false)
                .is_some()
            {
                adjusted.push(pose);
            }
        }
        let choices = if clear.is_empty() { adjusted } else { clear };
        if choices.is_empty() {
            return Err(format!(
                "No available PlayerStart for {}",
                self.default_pawn_class.name
            ));
        }
        use std::hash::BuildHasher;
        let random =
            std::collections::hash_map::RandomState::new().hash_one(&self.default_pawn_class.name);
        let index = ((u128::from(random) * choices.len() as u128) >> 64) as usize;
        Ok(choices[index])
    }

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
        let mut controller = None;
        let mut pawn = None;
        class
            .visit_defaults(content, |current, bytes, package, owner| {
                let default = package
                    .class_default_object(owner)
                    .map_err(|e| format!("Game mode object: {e}"))?;
                let fields = FPropertyTag::read(&bytes, &package, default)
                    .map_err(|e| format!("Read {}: {e}", default.name))?;
                for (name, slot) in [
                    ("PlayerControllerClass", &mut controller),
                    ("DefaultPawnClass", &mut pawn),
                ] {
                    if slot.is_none()
                        && let Some(field) = fields.iter().find(|f| f.name == name)
                    {
                        let index = field
                            .object_index()
                            .map_err(|e| format!("{name} reference: {e}"))?;
                        *slot = Some(
                            current
                                .reference(&package, index)
                                .map_err(|e| format!("Resolve {name}: {e}"))?,
                        );
                    }
                }
                Ok(controller.is_some() && pawn.is_some())
            })
            .map_err(|e| format!("Game mode inheritance: {e}"))?;
        Ok(Self {
            player_controller_class: controller
                .ok_or_else(|| format!("No Blueprint PlayerControllerClass for {}", class.name))?,
            default_pawn_class: pawn.unwrap_or_else(|| FGameClass {
                package: "/Script/Engine".into(),
                name: "DefaultPawn".into(),
            }),
            class,
        })
    }
}
