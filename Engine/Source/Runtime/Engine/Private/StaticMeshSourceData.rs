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

/// Retain one borrowed property stream through geometry, materials and derived-data setup.
pub(super) struct FStaticMeshSourceData<'a> {
    owner: FMeshExportIndex,
    pub fields: Vec<FPropertyTag<'a>>,
}

#[repr(transparent)]
#[derive(Clone, Copy)]
struct FMeshExportIndex(usize);

impl<'a> FStaticMeshSourceData<'a> {
    /// Resolve the owning asset once, before following its LOD references.
    pub fn read(bytes: &'a [u8], package: &FPackage) -> Result<Self, String> {
        let (owner, mesh) = package
            .exports
            .iter()
            .enumerate()
            .find(|(_, item)| {
                item.outer == 0
                    && (item.asset || package.summary.ue5 == 0)
                    && package.object(item.class) == Ok("StaticMesh")
            })
            .ok_or("Missing root static mesh")?;
        let fields = if package.summary.ue5 == 0 {
            Vec::new()
        } else {
            FPropertyTag::read(bytes, package, mesh)
                .map_err(|e| format!("Read {} source properties: {e}", mesh.name))?
        };
        Ok(Self {
            owner: FMeshExportIndex(owner),
            fields,
        })
    }
}

pub(super) struct FStaticMeshSourceModel<'a> {
    wrapper: Option<&'a FObjectExport>,
}

impl<'a> FStaticMeshSourceModel<'a> {
    /// Accumulate imported LOD geometry when no render bounds were serialized.
    fn imported_bounds(
        bytes: &[u8],
        package: &'a FPackage,
        source: &FStaticMeshSourceData<'_>,
        base: ue_core::box_sphere_bounds::FBoxSphereBounds,
    ) -> Result<ue_core::box_sphere_bounds::FBoxSphereBounds, String> {
        use ue_core::box_sphere_bounds::FBoxSphereBoundsBuilder;
        let Some(models) = source
            .fields
            .iter()
            .find(|field| field.name == "SourceModels")
        else {
            return Ok(base);
        };
        let records = models
            .structures(
                &package.names,
                package.summary.property_version(),
                "StaticMeshSourceModel",
            )
            .map_err(|e| format!("Decode LOD bound sources: {e}"))?;
        let mut builder = FBoxSphereBoundsBuilder::default();
        builder.append(base);
        for (index, record) in records.iter().enumerate().skip(1) {
            let Some(tag) = record
                .iter()
                .find(|item| item.name == "StaticMeshDescriptionBulkData")
            else {
                continue;
            };
            let id = tag
                .object_index()
                .map_err(|e| format!("Read LOD {index} source link: {e}"))?;
            if id == 0 {
                continue;
            }
            let wrapper = Self::description_export(package, source.owner.0, id)
                .map_err(|e| format!("Resolve imported LOD {index}: {e}"))?;
            let Some(buffer) = FEditorBulkData::mesh_payload(bytes, package, wrapper)
                .map_err(|e| format!("Read LOD {index} description: {e}"))?
            else {
                continue;
            };
            let raw = buffer
                .decompress(256 << 20)
                .map_err(|e| format!("Decompress LOD {index} bounds: {e}"))?;
            let mut mesh =
                FMeshDescription::read_with_edges(&raw, package.summary.fortnite_main, None)
                    .map_err(|e| format!("Read LOD {index} vertex positions: {e}"))?;
            let settings = crate::engine_types::FMeshBuildSettings::from_model(record, package)
                .map_err(|e| format!("Read imported LOD {index} settings: {e}"))?
                .unwrap_or_default();
            if let Some(bounds) = settings
                .vertex_builder()
                .build_vertex_buffer(&mut mesh, false)
                .map_err(|e| format!("Build LOD {index} bounds: {e}"))?
            {
                builder.append(bounds)
            }
        }
        builder
            .finish()
            .ok_or_else(|| "Missing base mesh bounds".into())
    }

    /// Resolve an optional high-resolution description owned by the static mesh export.
    fn high_resolution_source(
        bytes: &[u8],
        package: &'a FPackage,
        owner: usize,
        fields: &[FPropertyTag<'_>],
        build: &crate::engine_types::FMeshBuildSettings,
    ) -> Result<
        Option<(
            FMeshDescription,
            ue_core::box_sphere_bounds::FBoxSphereBounds,
        )>,
        String,
    > {
        let Some(source) = fields.iter().find(|tag| tag.name == "HiResSourceModel") else {
            return Ok(None);
        };
        let record = FPropertyTag::fields(
            &mut FArchive::new(source.data),
            &package.names,
            package.summary.property_version(),
        )
        .map_err(|e| format!("Decode high resolution source model: {e}"))?;
        let Some(tag) = record
            .iter()
            .find(|entry| entry.name == "StaticMeshDescriptionBulkData")
        else {
            return Ok(None);
        };
        let index = tag
            .object_index()
            .map_err(|e| format!("Decode high resolution mesh reference: {e}"))?;
        if index == 0 {
            return Ok(None);
        }
        let wrapper = Self::description_export(package, owner, index)
            .map_err(|e| format!("Resolve high resolution data: {e}"))?;
        let Some(buffer) = FEditorBulkData::mesh_payload(bytes, package, wrapper)
            .map_err(|e| format!("Read high resolution description: {e}"))?
        else {
            return Ok(None);
        };
        let raw = buffer
            .decompress(256 << 20)
            .map_err(|e| format!("Decompress high resolution mesh: {e}"))?;
        let mut mesh = FMeshDescription::read(&raw, package.summary.fortnite_main)
            .map_err(|e| format!("Read high resolution positions: {e}"))?;
        let Some(bounds) = build
            .vertex_builder()
            .build_vertex_buffer(&mut mesh, false)
            .map_err(|e| format!("Build high resolution positions: {e}"))?
        else {
            return Ok(None);
        };
        let FMeshDescription {
            positions,
            triangles,
            polygon_groups,
            materials,
            ..
        } = mesh;
        Ok(Some((
            FMeshDescription {
                positions,
                triangles,
                polygon_groups,
                materials,
                ..Default::default()
            },
            bounds,
        )))
    }

    /// Follow a source model reference only within its owning static mesh.
    fn description_export(
        package: &'a FPackage,
        owner: usize,
        index: i32,
    ) -> Result<&'a FObjectExport, String> {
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
                "Mesh description {} has outer {}, expected {}",
                wrapper.name,
                wrapper.outer,
                owner + 1
            ));
        }
        Ok(wrapper)
    }

    /// Resolve binary bounds and tagged editor properties through the same validation path.
    fn extended_bounds(
        data: &[u8],
        package: &FPackage,
    ) -> Result<ue_core::box_sphere_bounds::FBoxSphereBounds, String> {
        use ue_core::box_sphere_bounds::FBoxSphereBounds;
        if matches!(data.len(), 28 | 56) {
            return FBoxSphereBounds::from_property(data)
                .map_err(|e| format!("Read native bounds: {e}"));
        }
        let mut archive = FArchive::new(data);
        let fields = FPropertyTag::fields(
            &mut archive,
            &package.names,
            package.summary.property_version(),
        )
        .map_err(|e| format!("Read tagged bounds: {e}"))?;
        if archive.position != data.len() {
            return Err(format!(
                "Tagged bounds consumed {} of {} bytes",
                archive.position,
                data.len()
            ));
        }
        let mut bounds = FBoxSphereBounds::default();
        for field in fields {
            match field.name.as_str() {
                "Origin" => {
                    bounds.origin = FBoxSphereBounds::read_extension(field.data)
                        .map_err(|e| format!("Read bounds center: {e}"))?
                }
                "BoxExtent" => {
                    bounds.box_extent = FBoxSphereBounds::read_extension(field.data)
                        .map_err(|e| format!("Read box extent: {e}"))?
                }
                "SphereRadius" => {
                    bounds.sphere_radius = FBoxSphereBounds::read_radius(field.data)
                        .map_err(|e| format!("Read sphere radius: {e}"))?
                }
                _ => {}
            }
        }
        bounds
            .validated()
            .map_err(|e| format!("Check tagged bounds: {e}"))
    }

    /// Separate component culling bounds from the local box used for derived geometry.
    pub(super) fn render_bounds(
        bytes: &[u8],
        package: &'a FPackage,
        source: &FStaticMeshSourceData<'_>,
        mut base: ue_core::box_sphere_bounds::FBoxSphereBounds,
        render: &mut super::FStaticMeshRenderData,
        nanite: bool,
    ) -> Result<[ue_core::box_sphere_bounds::FBoxSphereBounds; 2], String> {
        use ue_core::box_sphere_bounds::FBoxSphereBounds;

        if package.summary.ue5 == 0 {
            return Ok([base; 2]);
        }
        let owner = source.owner.0;
        let root = &package.exports[owner];
        let fields = &source.fields;
        if nanite
            && let Some((mesh, bounds)) =
                Self::high_resolution_source(bytes, package, owner, fields, &render.build)
                    .map_err(|e| format!("Read {} high resolution geometry: {e}", root.name))?
        {
            base = bounds.union(base);
            render.high_resolution = Some(Box::new(mesh));
        }
        render.sections = crate::static_material::FMeshSectionInfoMap::read(fields, package)
            .map_err(|e| format!("Read {} section policies: {e}", root.name))?;
        let property = |key: &str| {
            fields
                .iter()
                .find(|tag| tag.name == key)
                .map(|tag| tag.data)
        };
        let extension = |key: &str| {
            property(key)
                .map(FBoxSphereBounds::read_extension)
                .transpose()
                .map(|v| v.unwrap_or_default())
                .map_err(|e| format!("Read {key}: {e}"))
        };
        let negative = extension("NegativeBoundsExtension")?;
        let positive = extension("PositiveBoundsExtension")?;
        if let Some(data) = property("ExtendedBounds") {
            let extended = Self::extended_bounds(data, package)
                .map_err(|e| format!("Decode {} extended bounds: {e}", root.name))?;
            if extended.sphere_radius > 0. {
                let local = extended
                    .extended(negative.map(|v| -v), positive.map(|v| -v))
                    .map_err(|e| format!("Recover {} unextended bounds: {e}", root.name))?;
                return Ok([local, extended]);
            }
        }
        let local = Self::imported_bounds(bytes, package, source, base)
            .map_err(|e| format!("Build {} local bounds: {e}", root.name))?;
        let extended = local
            .extended(negative, positive)
            .map_err(|e| format!("Extend {} component bounds: {e}", root.name))?;
        Ok([local, extended])
    }

    /// Follow the source model's object reference instead of relying on export or trailer order.
    fn read(
        source: &FStaticMeshSourceData<'_>,
        package: &'a FPackage,
        lod: FStaticMeshLODIndex,
    ) -> Result<Self, String> {
        let owner = source.owner.0;
        let mesh = &package.exports[owner];
        let fields = &source.fields;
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
        let wrapper = Self::description_export(package, owner, index)
            .map_err(|e| format!("Resolve {} description: {e}", mesh.name))?;
        Ok(Self {
            wrapper: Some(wrapper),
        })
    }

    /// Resolve an imported LOD while rejecting ambiguous packages without serialized references.
    pub(super) fn payload<'b>(
        header: &FStaticMeshSourceData<'_>,
        bytes: &'b [u8],
        package: &'a FPackage,
        lod: FStaticMeshLODIndex,
    ) -> Result<FCompressedBuffer<'b>, String> {
        let source =
            Self::read(header, package, lod).map_err(|e| format!("Read LOD {}: {e}", lod.0))?;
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
