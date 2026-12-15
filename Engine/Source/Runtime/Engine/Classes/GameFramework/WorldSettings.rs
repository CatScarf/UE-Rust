use crate::{UBookMark, UWorld, game_mode_base::FGameClass};
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::config::FConfigFile;

#[derive(Default, Debug)]
pub struct AWorldSettings {
    pub default_game_mode: Option<FGameClass>,
    pub global_gravity_z: Option<f64>,
}

impl AWorldSettings {
    /// Follow the persistent level's settings reference instead of matching object names globally.
    fn fields<'a>(bytes: &'a [u8], package: &FPackage) -> Result<Vec<FPropertyTag<'a>>, String> {
        for level in package
            .exports
            .iter()
            .filter(|e| e.name == "PersistentLevel")
        {
            if package
                .object(level.class)
                .map_err(|e| format!("Level class failed: {e}"))?
                != "Level"
            {
                continue;
            }
            let fields = FPropertyTag::read(bytes, package, level)
                .map_err(|e| format!("Level settings link failed: {e}"))?;
            let Some(settings) = fields.iter().find(|f| f.name == "WorldSettings") else {
                continue;
            };
            let index = settings
                .object_index()
                .map_err(|e| format!("Settings index failed: {e}"))?;
            let settings = UBookMark::local_fields(bytes, package, index, "WorldSettings")
                .map_err(|e| format!("World settings failed: {e}"))?;
            return Ok(settings);
        }
        Ok(Vec::new())
    }

    /// Resolve explicit class imports and the optional per-level gravity override.
    fn decode(package: &FPackage, fields: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let find = |name: &str| fields.iter().find(|f| f.name == name);
        let mut settings = Self::default();
        if let Some(field) = find("DefaultGameMode") {
            let id = field
                .object_index()
                .map_err(|e| format!("DefaultGameMode index: {e}"))?;
            if let Some(path) = package
                .imported_package(id)
                .map_err(|e| format!("Map game mode import: {e}"))?
            {
                let name = package
                    .object(id)
                    .map_err(|e| format!("Map mode class: {e}"))?;
                settings.default_game_mode = Some(FGameClass {
                    package: path.into(),
                    name: name.into(),
                });
            }
        }
        if find("bGlobalGravitySet").is_some_and(|flag| flag.flags & 16 != 0) {
            let value = if let Some(field) = find("GlobalGravityZ") {
                f32::from_le_bytes(
                    field
                        .data
                        .try_into()
                        .map_err(|e| format!("GlobalGravityZ value: {e}"))?,
                )
            } else {
                0.
            };
            if !value.is_finite() {
                return Err("Nonfinite world gravity".into());
            }
            settings.global_gravity_z = Some(f64::from(value));
        }
        Ok(settings)
    }

    /// Resolve the gravity used by scripted bodies from the already loaded map package.
    pub(crate) fn script_gravity(
        bytes: &[u8],
        map: &FPackage,
        content: &std::path::Path,
    ) -> Result<f64, String> {
        let fields = Self::fields(bytes, map).map_err(|e| format!("Read map gravity: {e}"))?;
        let settings = Self::decode(map, &fields).map_err(|e| format!("Decode gravity: {e}"))?;
        let path = content.join("../Config/DefaultEngine.ini");
        let config = if path
            .try_exists()
            .map_err(|e| format!("Physics settings path: {e}"))?
        {
            FConfigFile::read(&path).map_err(|e| format!("Physics configuration: {e}"))?
        } else {
            FConfigFile::default()
        };
        settings
            .gravity_z(&config)
            .map_err(|e| format!("Simulation gravity: {e}"))
    }

    /// Apply the physics configuration only when the world has no gravity override.
    pub fn gravity_z(&self, config: &FConfigFile) -> Result<f64, String> {
        if let Some(z) = self.global_gravity_z {
            return Ok(z);
        }
        let values = config.values("/Script/Engine.PhysicsSettings", "DefaultGravityZ");
        let Some(value) = values.last() else {
            return Ok(-980.);
        };
        let z = value
            .parse::<f64>()
            .map_err(|e| format!("DefaultGravityZ {value}: {e}"))?;
        if !z.is_finite() {
            return Err("Nonfinite project gravity".into());
        }
        Ok(z)
    }
}

impl UWorld {
    /// Share one package table between runtime world overrides and editor bookmark decoding.
    pub fn load_world_settings(&mut self, bytes: &[u8], editor: bool) -> Result<(), String> {
        let package = FPackage::read(bytes).map_err(|e| format!("World settings package: {e}"))?;
        let fields = AWorldSettings::fields(bytes, &package)
            .map_err(|e| format!("World settings fields: {e}"))?;
        self.settings = AWorldSettings::decode(&package, &fields)
            .map_err(|e| format!("World overrides: {e}"))?;
        if editor {
            self.bookmarks = UBookMark::from_settings(bytes, &package, &fields)
                .map_err(|e| format!("Editor bookmarks: {e}"))?;
        }
        Ok(())
    }
}
