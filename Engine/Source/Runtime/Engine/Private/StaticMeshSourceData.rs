use super::{FMeshDescription, FStaticMaterial};
use core_uobject::{bulk::FByteBulkData, package::FPackage};
use ue_core::archive::FArchive;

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

/// Load the base LOD from versioned source models stored before mesh description subobjects.
pub(super) fn read<'a>(
    ar: &mut FArchive<'a>,
    file: &'a [u8],
    package: &FPackage,
    count: usize,
) -> Result<(FMeshDescription, Vec<FStaticMaterial>), String> {
    let mut base = None;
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
        if lod == 0 {
            base =
                Some(FMeshDescription::read_legacy(&raw).map_err(|e| format!("Base mesh: {e}"))?);
        }
    }
    let mesh = base.ok_or("Missing base mesh description")?;
    let speed_tree = ar.boolean().map_err(|e| format!("SpeedTree wind: {e}"))?;
    if speed_tree {
        return Err("Unsupported legacy SpeedTree wind settings".into());
    }
    let slots = materials(ar, package).map_err(|e| format!("Legacy static materials: {e}"))?;
    Ok((mesh, slots))
}
