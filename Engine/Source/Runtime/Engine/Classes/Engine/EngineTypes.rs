use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

pub struct FMeshNaniteSettings {
    pub enabled: bool,
    pub normal_precision: i32,
}

impl Default for FMeshNaniteSettings {
    /// Keep meshes without serialized Nanite data on the standard vertex path.
    fn default() -> Self {
        Self {
            enabled: false,
            normal_precision: -1,
        }
    }
}

impl FMeshNaniteSettings {
    /// Read the build settings from the owning static mesh, independent of the source payload.
    pub fn read(bytes: &[u8], package: &FPackage) -> Result<Self, String> {
        let mut settings = Self::default();
        let Some(mesh) = package
            .exports
            .iter()
            .find(|item| item.asset && package.object(item.class) == Ok("StaticMesh"))
        else {
            return Ok(settings);
        };
        let tags = FPropertyTag::read(bytes, package, mesh)
            .map_err(|e| format!("Read mesh properties: {e}"))?;
        let Some(tag) = tags.iter().find(|field| field.name == "NaniteSettings") else {
            return Ok(settings);
        };
        let fields = FPropertyTag::fields(
            &mut FArchive::new(tag.data),
            &package.names,
            package.summary.property_version(),
        )
        .map_err(|e| format!("Read Nanite settings: {e}"))?;
        for field in fields {
            match field.name.as_str() {
                "bEnabled" => settings.enabled = field.flags & 16 != 0,
                "NormalPrecision" => {
                    settings.normal_precision = FArchive::new(field.data)
                        .i32("NormalPrecision")
                        .map_err(|e| format!("Read Nanite normal precision: {e}"))?
                }
                _ => {}
            }
        }
        Ok(settings)
    }
}
