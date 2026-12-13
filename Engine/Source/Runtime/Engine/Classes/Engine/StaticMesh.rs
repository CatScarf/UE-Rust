use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

#[derive(Debug, Clone, PartialEq)]
pub struct FStaticMaterial {
    pub name: String,
    pub imported_name: String,
    pub interface: Option<String>,
}

impl FStaticMaterial {
    /// Read mesh slot identities and material interface imports in serialized order.
    pub fn read(bytes: &[u8], package: &FPackage) -> Result<Vec<Self>, String> {
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing mesh asset")?;
        let fields = FPropertyTag::read(bytes, package, asset)
            .map_err(|e| format!("Static mesh tags failed: {e}"))?;
        let Some(array) = fields.iter().find(|v| v.name == "StaticMaterials") else {
            return Ok(Vec::new());
        };
        let items = array
            .structures(&package.names, package.summary.ue5, "StaticMaterial")
            .map_err(|e| format!("Static material list failed: {e}"))?;
        let mut slots = Vec::new();
        for props in items {
            let field = |name: &str| props.iter().find(|p| p.name == name);
            let read = |name: &str| match field(name) {
                Some(prop) => package
                    .names
                    .resolve(&mut FArchive::new(prop.data))
                    .map_err(|e| format!("{name} failed: {e}")),
                None => Ok(String::new()),
            };
            let interface = if let Some(prop) = field("MaterialInterface") {
                let index = prop
                    .object_index()
                    .map_err(|e| format!("Interface index failed: {e}"))?;
                package
                    .imported_package(index)
                    .map_err(|e| format!("Interface import failed: {e}"))?
                    .map(str::to_owned)
            } else {
                None
            };
            slots.push(Self {
                name: read("MaterialSlotName").map_err(|e| format!("Slot failed: {e}"))?,
                imported_name: read("ImportedMaterialSlotName")
                    .map_err(|e| format!("Import name failed: {e}"))?,
                interface,
            });
        }
        Ok(slots)
    }

    /// Resolve a source polygon group's imported slot before considering component overrides.
    pub fn resolve<'a>(
        slots: &'a [Self],
        overrides: &'a [Option<String>],
        group: &str,
    ) -> Option<&'a str> {
        let index = if slots.len() == 1 {
            0
        } else {
            if group.is_empty() {
                return None;
            }
            slots
                .iter()
                .position(|s| s.imported_name.eq_ignore_ascii_case(group))
                .or_else(|| {
                    slots
                        .iter()
                        .position(|s| s.name.eq_ignore_ascii_case(group))
                })?
        };
        overrides
            .get(index)
            .and_then(Option::as_deref)
            .or(slots[index].interface.as_deref())
    }
}
