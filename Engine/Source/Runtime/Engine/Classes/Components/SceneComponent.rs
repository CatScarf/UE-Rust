use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EComponentMobility {
    Static,
    Stationary,
    Movable,
}

#[derive(Clone)]
pub struct USceneComponent {
    pub name: String,
    pub mobility: EComponentMobility,
}

impl USceneComponent {
    /// Resolve the native static mesh actor default or its serialized byte enum override.
    pub fn static_mesh_root(
        name: String,
        package: &FPackage,
        properties: &[FPropertyTag<'_>],
    ) -> Result<Self, String> {
        let mobility = if let Some(field) = properties.iter().find(|tag| tag.name == "Mobility") {
            EComponentMobility::from_property(package, field, &name)
                .map_err(|e| format!("Read scene component mobility: {e}"))?
        } else {
            EComponentMobility::Static
        };
        Ok(Self { name, mobility })
    }
}

impl EComponentMobility {
    /// Decode both byte and named mobility properties before proxy construction.
    pub fn from_property(
        package: &FPackage,
        field: &FPropertyTag<'_>,
        name: &str,
    ) -> Result<Self, String> {
        Ok(match field.data {
            [0] => EComponentMobility::Static,
            [1] => EComponentMobility::Stationary,
            [2] => EComponentMobility::Movable,
            bytes if bytes.len() == 8 => {
                let value = package
                    .names
                    .resolve(&mut FArchive::new(bytes))
                    .map_err(|e| format!("Read {name} mobility: {e}"))?;
                match value.rsplit("::").next() {
                    Some("Static") => EComponentMobility::Static,
                    Some("Stationary") => EComponentMobility::Stationary,
                    Some("Movable") => EComponentMobility::Movable,
                    _ => return Err(format!("Unknown {name} mobility {value}")),
                }
            }
            bytes => return Err(format!("Invalid {name} mobility bytes {bytes:?}")),
        })
    }
}
