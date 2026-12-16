use super::{FMeshDescription, FStaticMaterial};
use core_uobject::{bulk::FByteBulkData, package::FPackage};
use ue_core::archive::FArchive;

use core_uobject::{editor_bulk::FEditorBulkData, property::FPropertyTag, resource::FObjectExport};
use ue_core::compressed::FCompressedBuffer;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(transparent)]
pub struct FStaticMeshLODIndex(pub u32);

impl FStaticMeshLODIndex {
    pub const BASE: Self = Self(0);
}

pub(super) struct FStaticMeshSourceModel<'a> {
    wrapper: Option<&'a FObjectExport>,
}

impl<'a> FStaticMeshSourceModel<'a> {
    /// Follow the source model's object reference instead of relying on export or trailer order.
    fn read(bytes: &[u8], package: &'a FPackage, lod: FStaticMeshLODIndex) -> Result<Self, String> {
        let (owner, mesh) = package
            .exports
            .iter()
            .enumerate()
            .find(|(_, item)| {
                item.outer == 0 && item.asset && package.object(item.class) == Ok("StaticMesh")
            })
            .ok_or("Missing root static mesh")?;
        let fields = FPropertyTag::read(bytes, package, mesh)
            .map_err(|e| format!("Read {} source properties: {e}", mesh.name))?;
        let Some(models) = fields.iter().find(|f| f.name == "SourceModels") else {
            if lod != FStaticMeshLODIndex::BASE {
                return Err(format!("Source LOD {} is absent", lod.0));
            }
            return Ok(Self { wrapper: None });
        };
        let records = models
            .structures(
                &package.names,
                package.summary.property_version(),
                "StaticMeshSourceModel",
            )
            .map_err(|e| format!("Decode source models: {e}"))?;
        let record = records
            .get(lod.0 as usize)
            .ok_or_else(|| format!("LOD {} outside {} source models", lod.0, records.len()))?;
        let Some(property) = record
            .iter()
            .find(|f| f.name == "StaticMeshDescriptionBulkData")
        else {
            if records.len() > 1 {
                return Err(format!("LOD {} has no imported source model", lod.0));
            }
            return Ok(Self { wrapper: None });
        };
        let index = property
            .object_index()
            .map_err(|e| format!("Read mesh description reference: {e}"))?;
        let slot = usize::try_from(index)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .ok_or_else(|| format!("Non-local mesh description reference {index}"))?;
        let wrapper = package
            .exports
            .get(slot)
            .ok_or_else(|| format!("Missing description export {index}"))?;
        if usize::try_from(wrapper.outer).ok() != Some(owner + 1) {
            return Err(format!(
                "Description {} is not owned by {}",
                wrapper.name, mesh.name
            ));
        }
        Ok(Self {
            wrapper: Some(wrapper),
        })
    }

    /// Resolve an imported LOD while rejecting ambiguous packages without serialized references.
    pub(super) fn payload<'b>(
        bytes: &'b [u8],
        package: &'a FPackage,
        lod: FStaticMeshLODIndex,
    ) -> Result<FCompressedBuffer<'b>, String> {
        let source =
            Self::read(bytes, package, lod).map_err(|e| format!("Read LOD {}: {e}", lod.0))?;
        if let Some(wrapper) = source.wrapper {
            return FEditorBulkData::mesh_payload(bytes, package, wrapper)
                .map_err(|e| format!("Load LOD {}: {e}", lod.0))?
                .ok_or_else(|| format!("Empty source mesh at LOD {}", lod.0));
        }
        let mut buffers = FEditorBulkData::local_payloads(bytes, package)
            .map_err(|e| format!("Read unbound source data: {e}"))?;
        if buffers.len() != 1 {
            return Err(format!(
                "Cannot identify source LOD {} among {} payloads",
                lod.0,
                buffers.len()
            ));
        }
        buffers.pop().ok_or_else(|| "Missing source mesh".into())
    }
}

/// Resolve the original and imported names as well as each material interface.
fn materials(ar: &mut FArchive<'_>, package: &FPackage) -> Result<Vec<FStaticMaterial>, String> {
    let count = ar
        .count("static materials")
        .map_err(|e| format!("Static slot count: {e}"))?;
    let mut slots = Vec::new();
    for index in 0..count {
        let reference = ar
            .i32("material")
            .map_err(|e| format!("Slot {index}: {e}"))?;
        let interface = package
            .imported_package(reference)
            .map_err(|e| format!("Slot {index} material: {e}"))?
            .map(str::to_owned);
        let name = package
            .names
            .resolve(ar)
            .map_err(|e| format!("Slot {index} name: {e}"))?;
        let imported_name = package
            .names
            .resolve(ar)
            .map_err(|e| format!("Slot {index} imported name: {e}"))?;
        ar.boolean()
            .map_err(|e| format!("Slot {index} UV initialized: {e}"))?;
        ar.boolean()
            .map_err(|e| format!("Slot {index} UV override: {e}"))?;
        ar.take(16)
            .map_err(|e| format!("Slot {index} UV densities: {e}"))?;
        slots.push(FStaticMaterial {
            interface,
            name,
            imported_name,
        })
    }
    Ok(slots)
}

/// Load an imported LOD from versioned source models stored before mesh description subobjects.
pub(super) fn read<'a>(
    ar: &mut FArchive<'a>,
    file: &'a [u8],
    package: &FPackage,
    count: usize,
    requested: FStaticMeshLODIndex,
) -> Result<(FMeshDescription, Vec<FStaticMaterial>), String> {
    let mut selected = None;
    for lod in 0..count {
        if !ar
            .boolean()
            .map_err(|e| format!("LOD {lod} validity: {e}"))?
        {
            continue;
        }
        let raw = FByteBulkData::read(ar, file, package.summary.bulk_data_start, 256 << 20)
            .map_err(|e| format!("LOD {lod} bulk: {e}"))?;
        ar.guid().map_err(|e| format!("LOD {lod} GUID: {e}"))?;
        ar.boolean()
            .map_err(|e| format!("LOD {lod} hash flag: {e}"))?;
        if lod == requested.0 as usize {
            selected = Some(
                FMeshDescription::read_legacy(&raw).map_err(|e| format!("LOD {lod} mesh: {e}"))?,
            );
        }
    }
    let mesh = selected
        .ok_or_else(|| format!("Missing imported mesh description for LOD {}", requested.0))?;
    let speed_tree = ar.boolean().map_err(|e| format!("SpeedTree wind: {e}"))?;
    if speed_tree {
        return Err("Unsupported legacy SpeedTree wind settings".into());
    }
    let slots = materials(ar, package).map_err(|e| format!("Legacy static materials: {e}"))?;
    Ok((mesh, slots))
}
