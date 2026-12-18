use crate::{body::UBodySetup, component::UStaticMeshComponent, partition::UWorldPartition};
use crate::{
    material_input::{FMaterialGraph, FMaterialResource},
    static_material::FStaticMaterial,
};
use asset_registry::FAssetData;
pub use mesh_description::FMeshDescription;
#[path = "StaticMeshInstanceData.rs"]
mod instance_data;
#[path = "Materials/MaterialInstanceSupport.rs"]
mod material_instance;
#[path = "Components/StaticMeshComponentMotion.rs"]
mod motion;
#[path = "StaticMeshNaniteData.rs"]
mod nanite_data;
#[path = "Components/ProceduralMeshComponentMotion.rs"]
mod procedural_motion;
#[path = "StaticMeshSceneProxy.rs"]
mod scene_proxy;
#[path = "Components/MeshComponentScript.rs"]
pub(crate) mod script_material;
#[path = "StaticMeshRender.rs"]
mod sections;
#[path = "StaticMeshSourceData.rs"]
mod source_data;
#[path = "Components/SplineMeshComponentMotion.rs"]
mod spline_motion;
#[path = "Components/TextRenderComponentMotion.rs"]
mod text_motion;
pub use material_instance::FMaterialUpdateContext;
pub use sections::{FFallbackTriangle, FMaterialBinding, FStaticMeshBatch, FStaticMeshSection};
pub use source_data::FStaticMeshLODIndex;
use std::{array, collections::BTreeMap, fs, path::PathBuf};
use ue_core::transform::FTransform;

pub type Triangle = [[f32; 3]; 3];
pub type FTangentTriangle = [[f32; 4]; 3];

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum EMeshView {
    Collision,
    Source,
}

/// Keep derived-data inputs independent of the position grid used for rendering.
#[derive(Default)]
pub(crate) struct FStaticMeshRenderData {
    pub distance_field_self_shadow_bias: f32,
    pub build: crate::engine_types::FMeshBuildSettings,
    pub bounds: Option<[ue_core::box_sphere_bounds::FBoxSphereBounds; 2]>,
    pub source_positions: Option<Box<[[f32; 3]]>>,
    pub sections: crate::static_material::FMeshSectionInfoMap,
    pub high_resolution: Option<Box<FMeshDescription>>,
    pub fallback: Option<Box<FMeshDescription>>,
}

enum Geometry {
    Collision(UBodySetup),
    Source(
        Box<FMeshDescription>,
        Vec<FStaticMaterial>,
        UBodySetup,
        bool,
        Box<FStaticMeshRenderData>,
    ),
}

impl Geometry {
    /// Build collision and rendering data from the base source model.
    fn source(bytes: &[u8], package: &core_uobject::package::FPackage) -> Result<Self, String> {
        let body = UBodySetup::read(bytes, package).map_err(|e| format!("Source body: {e}"))?;
        let (mesh, slots, nanite, settings) = render_model_with_settings(bytes, package)
            .map_err(|e| format!("Static mesh render data: {e}"))?;
        Ok(Self::Source(
            Box::new(mesh),
            slots,
            body,
            nanite,
            Box::new(settings),
        ))
    }
}

/// Decode local editor bulk data and its associated static material slots.
pub fn load_source_model(
    bytes: &[u8],
    package: &core_uobject::package::FPackage,
) -> Result<(FMeshDescription, Vec<FStaticMaterial>), String> {
    load_source_lod(bytes, package, FStaticMeshLODIndex::BASE)
        .map_err(|e| format!("Read source model: {e}"))
}

/// Decode an authored source LOD before reduction, Nanite packing or tangent recomputation.
pub fn load_source_lod(
    bytes: &[u8],
    package: &core_uobject::package::FPackage,
    lod: FStaticMeshLODIndex,
) -> Result<(FMeshDescription, Vec<FStaticMaterial>), String> {
    if package.summary.ue5 == 0 {
        return legacy_source(bytes, package, lod)
            .map_err(|e| format!("Load legacy LOD {}: {e}", lod.0));
    }
    let source = source_data::FStaticMeshSourceData::read(bytes, package)
        .map_err(|e| format!("Load source model header: {e}"))?;
    source_with_edges(&source, bytes, package, lod, None)
        .map_err(|e| format!("Load static mesh LOD {}: {e}", lod.0))
}

/// Build the renderable vertex basis without changing imported geometry or collision data.
pub(crate) fn load_render_model(
    bytes: &[u8],
    package: &core_uobject::package::FPackage,
) -> Result<(FMeshDescription, Vec<FStaticMaterial>, bool), String> {
    render_model_with_settings(bytes, package)
        .map(|(mesh, slots, nanite, _)| (mesh, slots, nanite))
        .map_err(|e| format!("Read component render model: {e}"))
}

type FRenderModel = (
    FMeshDescription,
    Vec<FStaticMaterial>,
    bool,
    FStaticMeshRenderData,
);

/// Preserve LOD build metadata independently of Nanite's vertex packing path.
fn render_model_with_settings(
    bytes: &[u8],
    package: &core_uobject::package::FPackage,
) -> Result<FRenderModel, String> {
    use crate::engine_types::{FMeshBuildSettings, FMeshNaniteSettings};
    let source = source_data::FStaticMeshSourceData::read(bytes, package)
        .map_err(|e| format!("Read render model header: {e}"))?;
    let nanite = FMeshNaniteSettings::from_tags(&source.fields, package)
        .map_err(|e| format!("Read Nanite geometry flags: {e}"))?;
    let settings = if package.summary.ue5 == 0 {
        None
    } else {
        FMeshBuildSettings::from_tags(&source.fields, package)
            .map_err(|e| format!("Read render LOD settings: {e}"))?
    };
    let mut hard = std::collections::BTreeSet::new();
    let edges = settings
        .as_ref()
        .is_some_and(|s| !nanite.enabled && s.recompute_normals)
        .then_some(&mut hard);
    let has_settings = settings.is_some();
    let (mut mesh, slots) =
        source_with_edges(&source, bytes, package, FStaticMeshLODIndex::BASE, edges)
            .map_err(|e| format!("Decode LOD geometry: {e}"))?;
    let build = settings.unwrap_or_default();
    if !nanite.enabled && has_settings && build.recompute_normals {
        static_mesh_description::FStaticMeshOperations::recompute_normals(
            &mut mesh,
            &hard,
            build.weighted_normals,
        )
        .map_err(|e| format!("Rebuild smooth normals: {e}"))?;
    }
    let base = build
        .vertex_builder()
        .build_vertex_buffer(&mut mesh, true)
        .map_err(|e| format!("Build source vertex buffer: {e}"))?
        .unwrap_or_default();
    let distance_field_self_shadow_bias = source
        .fields
        .iter()
        .find(|tag| tag.name == "DistanceFieldSelfShadowBias")
        .map(|tag| {
            tag.data
                .try_into()
                .map(f32::from_le_bytes)
                .map_err(|e| format!("Read mesh distance field self shadow bias: {e}"))
        })
        .transpose()
        .map_err(|e| format!("Read static mesh shadow defaults: {e}"))?
        .unwrap_or_default();
    if !distance_field_self_shadow_bias.is_finite() {
        return Err("Non-finite mesh distance field self shadow bias".into());
    }
    let mut render = FStaticMeshRenderData {
        distance_field_self_shadow_bias,
        build,
        ..Default::default()
    };
    render.bounds = Some(
        source_data::FStaticMeshSourceModel::render_bounds(
            bytes,
            package,
            &source,
            base,
            &mut render,
            nanite.enabled,
        )
        .map_err(|e| format!("Build static mesh render bounds: {e}"))?,
    );
    if nanite.enabled {
        // Larger meshes need the partitioner's leaf bounds to choose the grid.
        if (1..=nanite_builder::FPositionGrid::MAX_TRIANGLES).contains(&mesh.triangles.len()) {
            let grid = nanite_builder::FPositionGrid::from_leaves(
                &mesh.positions,
                [mesh.triangles.as_slice()],
                nanite.position_precision,
            )
            .map_err(|e| format!("Build single-cluster Nanite position grid: {e}"))?;
            if render.high_resolution.is_none() {
                render.source_positions = Some(mesh.positions.clone().into_boxed_slice());
            }
            grid.apply(&mut mesh.positions);
        }
        nanite_builder::FNormalEncoding::new(nanite.normal_precision).build(&mut mesh.normals);
        if render.high_resolution.is_none() {
            render.fallback = nanite_data::build_render_fallback(&mesh, &nanite)
                .map_err(|e| format!("Build Nanite fallback mesh: {e}"))?
                .map(Box::new);
        }
    } else if has_settings {
        let settings = &render.build;
        settings.pack_basis(&mut mesh);
        settings.pack_uvs(&mut mesh);
    }
    Ok((mesh, slots, nanite.enabled, render))
}

/// Decode source data and optionally retain the edge constraints for the mesh builder.
fn source_with_edges(
    header: &source_data::FStaticMeshSourceData<'_>,
    bytes: &[u8],
    package: &core_uobject::package::FPackage,
    lod: FStaticMeshLODIndex,
    hard: Option<&mut std::collections::BTreeSet<[usize; 2]>>,
) -> Result<(FMeshDescription, Vec<FStaticMaterial>), String> {
    if package.summary.ue5 == 0 {
        return legacy_source(bytes, package, lod)
            .map_err(|e| format!("Read legacy mesh source: {e}"));
    }
    let buffer = source_data::FStaticMeshSourceModel::payload(header, bytes, package, lod)
        .map_err(|e| format!("Source lookup failed: {e}"))?;
    let raw = buffer
        .decompress(256 << 20)
        .map_err(|e| format!("Source decompression failed: {e}"))?;
    let slots = FStaticMaterial::from_tags(&header.fields, package)
        .map_err(|e| format!("Material bindings failed: {e}"))?;
    FMeshDescription::read_with_edges(&raw, package.summary.fortnite_main, hard)
        .map(|mesh| (mesh, slots))
        .map_err(|e| format!("MeshDescription failed: {e}"))
}

/// Resolve the first uncooked raw source model and its original array of material interfaces.
fn legacy_source(
    bytes: &[u8],
    package: &core_uobject::package::FPackage,
    lod: FStaticMeshLODIndex,
) -> Result<(FMeshDescription, Vec<FStaticMaterial>), String> {
    use core_uobject::property::FPropertyTag;
    use ue_core::archive::FArchive;
    let summary = &package.summary;
    let item = package
        .exports
        .iter()
        .find(|e| package.object(e.class) == Ok("StaticMesh") && e.outer == 0)
        .ok_or("Missing legacy static mesh")?;
    let end = item
        .offset
        .checked_add(item.size)
        .ok_or("Mesh export overflow")?;
    let data = bytes
        .get(item.offset as usize..end as usize)
        .ok_or("Invalid mesh export")?;
    let mut ar = FArchive::new(data);
    let tags = FPropertyTag::fields(&mut ar, &package.names, summary.ue4)
        .map_err(|e| format!("Legacy mesh tags: {e}"))?;
    let sources = tags
        .iter()
        .find(|t| t.name == "SourceModels")
        .ok_or("No source models")?;
    let count = FArchive::new(sources.data)
        .count("source models")
        .map_err(|e| format!("LOD count: {e}"))?;
    if lod.0 as usize >= count {
        return Err(format!("Source LOD {} outside {count} models", lod.0));
    }
    let mut slots = Vec::new();
    if let Some(array) = tags.iter().find(|t| t.name == "Materials") {
        let mut refs = FArchive::new(array.data);
        let count = refs
            .count("Materials")
            .map_err(|e| format!("Slot count: {e}"))?;
        for i in 0..count {
            let id = refs.i32("material").map_err(|e| format!("Slot {i}: {e}"))?;
            let interface = package
                .imported_package(id)
                .map_err(|e| format!("Slot {i} material: {e}"))?
                .map(str::to_owned);
            let name = package
                .object(id)
                .map_err(|e| format!("Slot {i} name: {e}"))?
                .to_owned();
            slots.push(FStaticMaterial {
                imported_name: name.clone(),
                name,
                interface,
            });
        }
    }
    if ar.boolean().map_err(|e| format!("Mesh GUID flag: {e}"))? {
        ar.guid().map_err(|e| format!("Mesh GUID: {e}"))?;
    }
    let strip = ar.take(2).map_err(|e| format!("Mesh strip flags: {e}"))?;
    if strip[0] & 1 != 0 || ar.boolean().map_err(|e| format!("Cooked flag: {e}"))? {
        return Err("Stripped source model".into());
    }
    ar.i32("BodySetup").map_err(|e| format!("Mesh body: {e}"))?;
    ar.i32("NavCollision")
        .map_err(|e| format!("Nav collision: {e}"))?;
    ar.string().map_err(|e| format!("High-res source: {e}"))?;
    ar.i32("SourceCRC")
        .map_err(|e| format!("Source CRC: {e}"))?;
    ar.guid().map_err(|e| format!("Lighting GUID: {e}"))?;
    let sockets = ar
        .count("Sockets")
        .map_err(|e| format!("Socket count: {e}"))?;
    ar.take(sockets * 4)
        .map_err(|e| format!("Socket references: {e}"))?;
    if summary.editor_version() >= 35 {
        return source_data::read(&mut ar, bytes, package, count, lod)
            .map_err(|e| format!("Inline MeshDescription: {e}"));
    }
    for level in 0..lod.0 {
        raw_mesh::FRawMeshBulkData::skip(&mut ar, bytes, summary.bulk_data_start)
            .map_err(|e| format!("Skip source LOD {level}: {e}"))?;
    }
    let raw = raw_mesh::FRawMeshBulkData::read(&mut ar, bytes, summary.bulk_data_start)
        .map_err(|e| format!("Read source LOD {}: {e}", lod.0))?;
    let materials = slots.iter().map(|s| s.imported_name.clone()).collect();
    let mesh = raw_mesh::FRawMesh::description(&raw, materials)
        .map_err(|e| format!("Legacy source topology: {e}"))?;
    Ok((mesh, slots))
}

/// Indexed positions shared by solid identification and wireframe passes.
pub struct FPositionVertexBuffer {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl FPositionVertexBuffer {
    /// Preserve asset vertex identities and section winding for a resident ray tracing LOD.
    pub fn from_mesh_description(mesh: &FMeshDescription) -> Result<Self, String> {
        let mut indices = Vec::with_capacity(mesh.triangles.len() * 3);
        for &vertex in mesh.triangles.iter().flatten() {
            if vertex >= mesh.positions.len() {
                return Err(format!(
                    "Local vertex {vertex} exceeds position count {}",
                    mesh.positions.len()
                ));
            }
            indices.push(u32::try_from(vertex).map_err(|e| format!("Local vertex {vertex}: {e}"))?);
        }
        Ok(Self {
            positions: mesh.positions.clone(),
            indices,
        })
    }

    /// Merge identical corners without changing triangle order or winding.
    pub fn from_triangles(faces: &[Triangle]) -> Result<Self, String> {
        let mut corners = std::collections::HashMap::with_capacity(faces.len());
        let mut positions = Vec::new();
        let mut indices = Vec::with_capacity(faces.len() * 3);
        for &point in faces.as_flattened() {
            let next = u32::try_from(positions.len())
                .map_err(|e| format!("Position buffer vertex count: {e}"))?;
            let index = corners.entry(point.map(f32::to_bits)).or_insert_with(|| {
                positions.push(point);
                next
            });
            indices.push(*index);
        }
        Ok(Self { positions, indices })
    }
}

pub struct FStaticMeshInstance {
    pub(crate) card_build: Vec<crate::mesh_card_build::FMeshCardBuild>,
    pub max_draw_distance: f32,
    pub ld_max_draw_distance: f32,
    pub allow_cull_distance_volume: bool,
    pub static_mobility: bool,
    pub(crate) custom_depth_stencil: Option<u8>,
    pub(crate) receives_decals: bool,
    pub landscape: Option<Box<landscape::ALandscapeProxy>>,
    original: Option<Box<Self>>,
    procedural_source: Option<Box<FMeshDescription>>,
    procedural_revision: u64,
    displaced: Option<scene_proxy::FDisplacedMesh>,
    render_id: u64,
    resident_revision: u64,
    position_revision: u64,
    surface_cache_revision: u64,
    positions: std::sync::OnceLock<Result<FPositionVertexBuffer, String>>,
    packed: std::sync::OnceLock<render_core::FShaderParameters>,
    vertex_colors: Vec<[[u8; 4]; 3]>,
    local_bounds: [[f32; 3]; 2],
    extra_uvs: Vec<Vec<[[f32; 2]; 3]>>,
    uv0: Vec<[[f32; 2]; 3]>,
    transform: FTransform,
    pub root: Option<crate::scene_component::USceneComponent>,
    pub slots: Vec<String>,
    groups: Vec<usize>,
    sections: Vec<FStaticMeshSection>,
    defaults: Vec<Option<String>>,
    overridden: Vec<bool>,
    pub static_materials: Vec<FStaticMaterial>,
    pub material: Option<String>,
    pub surface: Option<Result<FMaterialResource, String>>,
    pub package: String,
    pub center: [f32; 3],
    pub size: [f32; 3],
    pub(crate) faces: Vec<Triangle>,
    pub(crate) nanite_ranges: Vec<std::ops::Range<usize>>,
    pub(crate) fallback: Option<Box<nanite_data::FStaticMeshFallback>>,
    local_normals: Vec<Triangle>,
    local_tangents: Vec<FTangentTriangle>,
    tangents: Vec<FTangentTriangle>,
    normals: Vec<Triangle>,
    labels: Vec<text_motion::FTextSection>,
    motion: Option<Box<motion::FComponentMotion>>,
    component_materials: script_material::FComponentMaterialState,
    spline_sources: BTreeMap<i32, spline_motion::FSplineMeshSource>,
    reference_pose: Option<(FTransform, Vec<Triangle>)>,
    pub(crate) tree: geometry_core::TMeshAABBTree3,
    pub(crate) collision: Option<Box<crate::static_mesh_collision::FStaticMeshCollision>>,
}

impl FStaticMeshInstance {
    /// Apply intersecting CullDistanceVolumes to resolve runtime max draw distances.
    pub fn apply_cull_distances(
        &mut self,
        volumes: &[crate::volume::FLevelVolume],
        actor_transform: FTransform,
    ) {
        if volumes.is_empty() {
            return;
        }
        if self.allow_cull_distance_volume && self.static_mobility {
            let origin = actor_transform.translation.map(|v| v as f32);
            let half = self.size.map(|v| v * 0.5);
            let radius = (half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt();
            let mut distance = self.ld_max_draw_distance;
            let mut matched = self.ld_max_draw_distance > 0.;
            for volume in volumes {
                if let Some(next) = volume.cull_distance_for(origin, radius, distance) {
                    distance = next;
                    matched = true;
                }
            }
            if matched {
                self.max_draw_distance = if distance > 0. { distance } else { f32::MAX };
            }
        }
        for build in &mut self.card_build {
            if !build.proxy.allow_cull_distance_volume || !build.proxy.static_mobility {
                continue;
            }
            let bounds = build.bounds();
            let center = bounds.origin.map(|v| v as f32);
            let mut distance = self.ld_max_draw_distance;
            let mut matched = false;
            for volume in volumes {
                if let Some(next) =
                    volume.cull_distance_for(center, bounds.sphere_radius as f32, distance)
                {
                    distance = next;
                    matched = true;
                }
            }
            if matched {
                build.proxy.max_draw_distance = if distance > 0. { distance } else { f32::MAX };
            }
        }
    }

    /// Report whether this instance lies farther from the view than its active max draw distance.
    pub fn is_distance_culled(&self, view_origin: [f32; 3]) -> bool {
        if self.max_draw_distance <= 0. || self.max_draw_distance >= f32::MAX * 0.5 {
            return false;
        }
        let dx = self.center[0] - view_origin[0];
        let dy = self.center[1] - view_origin[1];
        let dz = self.center[2] - view_origin[2];
        dx * dx + dy * dy + dz * dz > self.max_draw_distance * self.max_draw_distance
    }

    /// Resolve a vertex factory texture coordinate stream by its material channel.
    pub fn texture_channel(&self, channel: u8) -> &[[[f32; 2]; 3]] {
        if let Some(stream) = self.customized_uv(channel) {
            return stream;
        }
        if channel == 0 {
            &self.uv0
        } else {
            self.extra_uvs
                .get(usize::from(channel) - 1)
                .map_or(&[], Vec::as_slice)
        }
    }

    /// Assemble raw mesh UV0..UV7 corner coordinates for vertex shader evaluation.
    pub fn vertex_uvs(&self, triangle: usize) -> [[[f32; 2]; 8]; 3] {
        scene_proxy::FDynamicMeshVertexFactory::corner_uvs(&self.uv0, &self.extra_uvs, triangle)
    }

    /// Fetch per-corner RGBA values with the default white stream for unpainted triangles.
    pub fn vertex_colors(&self, face: usize) -> [[u8; 4]; 3] {
        self.vertex_colors
            .get(face)
            .copied()
            .unwrap_or([[255; 4]; 3])
    }

    /// Allocate a process-local identity independent of recycled CPU addresses.
    fn allocate_render_id() -> u64 {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    /// Track vertex ownership separately from transform revisions.
    pub fn render_id(&self) -> u64 {
        self.render_id
    }

    /// Cache indexed world-space positions until the component transform changes.
    pub fn position_buffer(&self) -> Result<&FPositionVertexBuffer, String> {
        self.positions
            .get_or_init(|| FPositionVertexBuffer::from_triangles(self.render_faces()))
            .as_ref()
            .map_err(|e| format!("Index {} positions: {e}", self.package))
    }

    /// Expose the transformed triangles without permitting stale acceleration data.
    pub fn faces(&self) -> &[Triangle] {
        &self.faces
    }

    /// Preserve the imported UV0 corners in the exact order of the transformed triangles.
    pub fn texture_coordinates(&self) -> &[[[f32; 2]; 3]] {
        &self.uv0
    }

    /// Resolve the live triangle interval for one non-instanced primitive component.
    pub fn component_faces(&self, id: i32) -> Option<&[Triangle]> {
        let (range, _) = self.collision.as_ref()?.component(id)?;
        self.faces.get(range)
    }

    /// Read the world-space corner normals in source triangle order.
    pub fn normals(&self) -> &[Triangle] {
        &self.normals
    }

    /// Read the world-space corner tangent frames in source triangle order.
    pub fn tangents(&self) -> &[FTangentTriangle] {
        &self.tangents
    }

    /// Count the packed hierarchy and per-triangle rows without materializing an upload.
    pub fn ray_tracing_layout(&self) -> (usize, usize) {
        let stride = if self.uv0.is_empty() && self.card_build.is_empty() {
            3
        } else {
            5
        };
        (
            self.render_tree().nodes.len() * 2 + self.faces.len() * stride,
            stride,
        )
    }

    /// Keep packed node bounds, vertex normals and UVs until the next successful transform.
    pub fn ray_tracing_geometry(&self) -> &render_core::FShaderParameters {
        self.packed
            .get_or_init(|| self.pack_tree(self.render_tree()))
    }

    /// Pack a whole mesh or an individual section using original triangle indices.
    fn pack_tree(&self, tree: &geometry_core::TMeshAABBTree3) -> render_core::FShaderParameters {
        let mut data = render_core::FShaderParameters::default();
        let (_, stride) = self.ray_tracing_layout();
        for node in &tree.nodes {
            let pad: [f32; 3] = std::array::from_fn(|i| {
                0.001 + node.min[i].abs().max(node.max[i].abs()) * f32::EPSILON * 4.
            });
            data.push(
                std::array::from_fn(|i| node.min[i] - pad[i]),
                f32::from_bits((node.skip * 2 + node.end * stride) as u32),
            );
            data.push(
                std::array::from_fn(|i| node.max[i] + pad[i]),
                node.count as f32,
            );
            for &face in &tree.triangles[node.end - node.count..node.end] {
                let [a, b, c] = self.render_faces()[face];
                let [na, nb, nc] = self.normals.get(face).copied().unwrap_or_default();
                data.push_vertex(a, na);
                data.push_vertex(std::array::from_fn(|axis| b[axis] - a[axis]), nb);
                data.push_vertex(std::array::from_fn(|axis| c[axis] - a[axis]), nc);
                if stride == 5 {
                    let [p, q, r] = self.uv0.get(face).copied().unwrap_or_default();
                    let id = self.card_instance(face);
                    let owner = id.map_or(u32::MAX, |id| id as u32);
                    let segment = id
                        .map(|id| self.card_segment_flags(id, face))
                        .unwrap_or_default();
                    data.push([p[0], p[1], q[0]], q[1]);
                    data.push(
                        [r[0], r[1], f32::from_bits(owner)],
                        f32::from_bits(segment.bits()),
                    );
                }
            }
        }
        data
    }

    /// Expose complete per-corner tangent frames only when all source axes are usable.
    pub fn tangent_frame(&self, triangle: usize) -> Option<FTangentTriangle> {
        let frame = *self.tangents.get(triangle)?;
        let normals = self.normals.get(triangle)?;
        for ([x, y, z, w], [a, b, c]) in frame.into_iter().zip(*normals) {
            let cross = [b * z - c * y, c * x - a * z, a * y - b * x];
            if w.abs() != 1. || cross.iter().map(|v| v * v).sum::<f32>() < 1e-8 {
                return None;
            }
        }
        Some(frame)
    }

    /// Apply the instance determinant to handedness when a mirrored axis flips the basis.
    fn world_tangents(source: &[FTangentTriangle], pose: FTransform) -> Vec<FTangentTriangle> {
        let signs = Self::axis_signs(pose);
        let determinant = signs.into_iter().product::<f64>() as f32;
        source
            .iter()
            .map(|face| {
                face.map(|[x, y, z, w]| {
                    let [x, y, z] = Self::world_direction([x, y, z], pose, signs);
                    [x, y, z, w * determinant]
                })
            })
            .collect()
    }

    /// Keep only non-degenerate signed axes from the instance transform.
    fn axis_signs(pose: FTransform) -> [f64; 3] {
        pose.scale
            .map(|s| if s.abs() < 1e-8 { 0. } else { s.signum() })
    }

    /// Rotate a signed local direction and guard degenerate vertex data.
    fn world_direction(direction: [f32; 3], pose: FTransform, signs: [f64; 3]) -> [f32; 3] {
        let n = pose
            .rotation
            .rotate(array::from_fn(|i| f64::from(direction[i]) * signs[i]));
        let length = n.iter().map(|v| v * v).sum::<f64>().sqrt();
        if length > 1e-12 {
            n.map(|v| (v / length) as f32)
        } else {
            [0.; 3]
        }
    }

    /// Remove axis lengths from the local vertex factory basis while retaining reflections.
    pub(crate) fn world_normals(source: &[Triangle], pose: FTransform) -> Vec<Triangle> {
        let signs = Self::axis_signs(pose);
        source
            .iter()
            .map(|face| face.map(|n| Self::world_direction(n, pose, signs)))
            .collect()
    }

    /// Request recapture of the resident Lumen pages without rebuilding geometry.
    pub fn invalidate_lumen_surface_cache(&mut self) {
        self.surface_cache_revision = self.surface_cache_revision.wrapping_add(1);
    }

    /// Let each independent view observe material invalidation exactly once.
    pub fn surface_cache_revision(&self) -> u64 {
        self.surface_cache_revision
    }

    /// Identify changes that invalidate cached hardware depth geometry.
    pub fn position_revision(&self) -> u64 {
        self.position_revision
    }

    /// Isolate per-frame component motion from the resident level geometry.
    pub fn has_component_motion(&self) -> bool {
        self.motion.is_some() || self.labels.iter().any(|label| label.changed())
    }

    /// Refit world-space triangles and picking bounds after a viewport transform.
    pub fn transform(&mut self, old: FTransform, next: FTransform) -> Result<(), String> {
        if self.faces.is_empty() || old.scale.iter().any(|v| v.abs() < 1e-8) {
            return Err("Non-invertible mesh transform".into());
        }
        // Reproject from the first pose to avoid accumulating f32 drift across edits.
        let (base, original) = self
            .reference_pose
            .get_or_insert_with(|| (old, self.faces.clone()));
        let [x, y, z, w] = base.rotation.0;
        let inverse = ue_core::transform::FQuat([-x, -y, -z, w]);
        let mut faces = original.clone();
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        let restore = next.translation == base.translation
            && next.rotation.0 == base.rotation.0
            && next.scale == base.scale;
        for point in faces.iter_mut().flatten() {
            if !restore {
                let local = inverse.rotate(array::from_fn(|i| {
                    f64::from(point[i]) - base.translation[i]
                }));
                *point = next
                    .position(array::from_fn(|i| local[i] / base.scale[i]))
                    .map(|v| v as f32);
            }
            for i in 0..3 {
                if !point[i].is_finite() {
                    return Err(format!("Invalid vertex in {}", self.package));
                }
                low[i] = low[i].min(point[i]);
                high[i] = high[i].max(point[i]);
            }
        }
        let center = array::from_fn(|i| low[i] * 0.5 + high[i] * 0.5);
        let size = array::from_fn(|i| high[i] - low[i]);
        let normals = Self::world_normals(&self.local_normals, next);
        let displaced = scene_proxy::FDisplacedMesh::build(
            scene_proxy::FDisplacementSource {
                sections: &self.sections,
                faces: &faces,
                normals: &normals,
                tangents: &self.tangents,
                uv: &self.uv0,
                extra_uvs: &self.extra_uvs,
                colors: &self.vertex_colors,
                center,
                size,
                local_bounds: self.local_bounds,
                transform: next,
            },
            None,
        )
        .map_err(|e| format!("Reproject vertex offsets for {}: {e}", self.package))?;
        if let Some(body) = &mut self.collision {
            body.refit(next)
                .map_err(|e| format!("Refit collision: {e}"))?
        }
        self.transform = next;
        self.center = center;
        self.size = size;
        self.displaced = displaced;
        self.packed.take();
        for section in &mut self.sections {
            section.invalidate()
        }
        self.positions.take();
        self.position_revision = self.position_revision.wrapping_add(1);
        self.resident_revision = self.position_revision;
        self.tree = geometry_core::TMeshAABBTree3::build(&faces);
        self.faces = faces;
        self.normals = normals;
        self.tangents = Self::world_tangents(&self.local_tangents, next);
        for label in &mut self.labels {
            label.refit(next);
        }
        for build in &mut self.card_build {
            build.transform = next.child(build.local, [false; 3]);
        }
        Ok(())
    }

    /// Retrieve a resolved material without discarding the diagnostic on unsupported slots.
    pub fn resource(&self) -> Option<&FMaterialResource> {
        self.surface.as_ref()?.as_ref().ok()
    }

    /// Transform source vertices while retaining UV seams at triangle corners.
    pub fn source(package: String, mesh: &FMeshDescription, t: FTransform) -> Result<Self, String> {
        Self::from_source(package, mesh, t, Vec::new())
            .map_err(|e| format!("Build source geometry: {e}"))
    }

    /// Retain empty font pages as valid groups without inventing degenerate geometry.
    fn from_source(
        package: String,
        mesh: &FMeshDescription,
        t: FTransform,
        labels: Vec<text_motion::FTextSection>,
    ) -> Result<Self, String> {
        if (mesh.triangles.is_empty() && labels.is_empty())
            || (!mesh.polygon_groups.is_empty()
                && mesh.polygon_groups.len() != mesh.triangles.len())
            || (mesh.materials.len() > 1
                && mesh.polygon_groups.is_empty()
                && !mesh.triangles.is_empty())
            || (!mesh.colors.is_empty() && mesh.colors.len() != mesh.triangles.len())
            || (!mesh.normals.is_empty() && mesh.normals.len() != mesh.triangles.len())
            || (!mesh.tangents.is_empty() && mesh.tangents.len() != mesh.triangles.len())
            || mesh
                .extra_uvs
                .iter()
                .any(|s| !s.is_empty() && s.len() != mesh.triangles.len())
            || (!mesh.uv0.is_empty() && mesh.uv0.len() != mesh.triangles.len())
        {
            return Err("Invalid source mesh channel counts".into());
        }
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        let mut local_low = [f32::INFINITY; 3];
        let mut local_high = [f32::NEG_INFINITY; 3];
        let mut points = Vec::with_capacity(mesh.positions.len());
        for p in &mesh.positions {
            for k in 0..3 {
                local_low[k] = local_low[k].min(p[k]);
                local_high[k] = local_high[k].max(p[k]);
            }
            let v = t.position(p.map(f64::from)).map(|x| x as f32);
            if !v.iter().all(|x| x.is_finite()) {
                return Err(format!("Source position overflow in {package}"));
            }
            points.push(v);
        }
        let local_bounds = if mesh.positions.is_empty() {
            [[0.; 3]; 2]
        } else {
            [local_low, local_high]
        };
        let mut faces = Vec::with_capacity(mesh.triangles.len());
        for &face in &mesh.triangles {
            if face.iter().any(|&i| i >= points.len()) {
                return Err(format!("Invalid source triangle in {package}"));
            }
            let tri = face.map(|i| points[i]);
            for p in tri {
                for k in 0..3 {
                    low[k] = low[k].min(p[k]);
                    high[k] = high[k].max(p[k]);
                }
            }
            faces.push(tri);
        }
        if faces.is_empty() {
            low = t.translation.map(|v| v as f32);
            high = low;
        }
        let center = array::from_fn(|i| low[i] * 0.5 + high[i] * 0.5);
        let size = array::from_fn(|i| high[i] - low[i]);
        Ok(Self {
            package,
            center,
            size,
            card_build: Vec::new(),
            max_draw_distance: f32::MAX,
            ld_max_draw_distance: 0.,
            allow_cull_distance_volume: true,
            static_mobility: true,
            custom_depth_stencil: None,
            receives_decals: true,
            packed: Default::default(),
            original: None,
            procedural_source: None,
            nanite_ranges: Vec::new(),
            fallback: None,
            procedural_revision: 0,
            displaced: None,
            render_id: Self::allocate_render_id(),
            resident_revision: 0,
            position_revision: 0,
            surface_cache_revision: 0,
            positions: Default::default(),
            tree: geometry_core::TMeshAABBTree3::build(&faces),
            faces,
            labels,
            landscape: None,
            motion: None,
            component_materials: Default::default(),
            spline_sources: Default::default(),
            reference_pose: None,
            collision: None,
            root: None,
            material: None,
            static_materials: Vec::new(),
            surface: None,
            local_normals: mesh.normals.clone(),
            local_tangents: mesh.tangents.clone(),
            tangents: Self::world_tangents(&mesh.tangents, t),
            normals: Self::world_normals(&mesh.normals, t),
            vertex_colors: mesh.colors.clone(),
            local_bounds,
            uv0: mesh.uv0.clone(),
            transform: t,
            extra_uvs: mesh.extra_uvs.clone(),
            slots: mesh.materials.clone(),
            groups: mesh.polygon_groups.clone(),
            sections: Vec::new(),
            defaults: Vec::new(),
            overridden: Vec::new(),
        })
    }

    /// Expand native indexed triangles into a world-space collision view.
    pub fn build(
        package: String,
        body: &UBodySetup,
        t: FTransform,
    ) -> Result<Option<Self>, String> {
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        let mut faces = Vec::new();
        for hull in &body.hulls {
            let mut vertices = Vec::with_capacity(hull.vertices.len());
            for &point in &hull.vertices {
                let p = t.position(point).map(|v| v as f32);
                if !p.iter().all(|x| x.is_finite()) {
                    return Err(format!("Invalid collision point in {package}"));
                }
                for i in 0..3 {
                    low[i] = low[i].min(p[i]);
                    high[i] = high[i].max(p[i]);
                }
                vertices.push(p);
            }
            for &face in &hull.indices {
                if face.iter().any(|&i| i >= vertices.len()) {
                    return Err(format!("Invalid triangle in {package}"));
                }
                faces.push(face.map(|i| vertices[i]));
            }
        }
        if faces.is_empty() {
            return Ok(None);
        }
        let center = array::from_fn(|i| low[i] * 0.5 + high[i] * 0.5);
        let size = array::from_fn(|i| high[i] - low[i]);
        Ok(Some(Self {
            package,
            center,
            size,
            card_build: Vec::new(),
            max_draw_distance: f32::MAX,
            ld_max_draw_distance: 0.,
            allow_cull_distance_volume: true,
            static_mobility: true,
            custom_depth_stencil: None,
            receives_decals: true,
            packed: Default::default(),
            original: None,
            procedural_source: None,
            nanite_ranges: Vec::new(),
            fallback: None,
            procedural_revision: 0,
            displaced: None,
            render_id: Self::allocate_render_id(),
            resident_revision: 0,
            position_revision: 0,
            surface_cache_revision: 0,
            positions: Default::default(),
            tree: geometry_core::TMeshAABBTree3::build(&faces),
            faces,
            labels: Vec::new(),
            landscape: None,
            motion: None,
            component_materials: Default::default(),
            spline_sources: Default::default(),
            reference_pose: None,
            collision: None,
            root: None,
            material: None,
            static_materials: Vec::new(),
            surface: None,
            local_normals: Vec::new(),
            local_tangents: Vec::new(),
            tangents: Vec::new(),
            normals: Vec::new(),
            vertex_colors: Vec::new(),
            local_bounds: [low, high],
            uv0: Vec::new(),
            transform: FTransform::identity(),
            extra_uvs: Vec::new(),
            slots: Vec::new(),
            groups: Vec::new(),
            sections: Vec::new(),
            defaults: Vec::new(),
            overridden: Vec::new(),
        }))
    }
}

pub struct FStaticMeshScene {
    pub mode: EMeshView,
    pub components: Vec<Option<FStaticMeshInstance>>,
    pub unresolved: Vec<String>,
}

impl FStaticMeshScene {
    /// Cache source geometry separately from the material bindings of each placed component.
    fn cache_geometry(
        mode: EMeshView,
        name: &str,
        cache: &mut BTreeMap<String, Option<Geometry>>,
        unresolved: &mut Vec<String>,
        resolve: &impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<(), String> {
        if cache.contains_key(name) {
            return Ok(());
        }
        let path = resolve(name).map_err(|e| format!("Failed to locate {name}: {e}"))?;
        let body = if let Some(path) = path {
            let bytes =
                fs::read(&path).map_err(|e| format!("Mesh {} read failed: {e}", path.display()))?;
            let package = core_uobject::package::FPackage::read(&bytes)
                .map_err(|e| format!("{name} header failed: {e}"))?;
            if !package.matches_asset(name, "StaticMesh") {
                return Err(format!(
                    "Package {} does not match {name}",
                    package.summary.name
                ));
            }
            match mode {
                EMeshView::Collision => {
                    let body = UBodySetup::read(&bytes, &package)
                        .map_err(|e| format!("{name} collision failed: {e}"))?;
                    if body.hulls.is_empty() {
                        unresolved.push(name.to_owned());
                        None
                    } else {
                        Some(Geometry::Collision(body))
                    }
                }
                EMeshView::Source => match Geometry::source(&bytes, &package) {
                    Ok(model) => Some(model),
                    Err(e) => {
                        unresolved.push(format!("{name}: {e}"));
                        None
                    }
                },
            }
        } else {
            unresolved.push(name.to_owned());
            None
        };
        cache.insert(name.to_owned(), body);
        Ok(())
    }

    /// Resolve static mesh components once per actor and geometry once per package.
    pub fn load(
        mode: EMeshView,
        world: &UWorldPartition,
        assets: &[FAssetData],
        default_surface: Option<&str>,
        resolve: impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<Self, String> {
        use crate::mesh_card_build::FCardSource;
        use crate::static_mesh_collision::{FComponentShape, FStaticMeshCollision};
        let content = world
            .source
            .first()
            .and_then(|&id| assets.get(id))
            .and_then(|asset| {
                asset.path.ancestors().find(|dir| {
                    dir.file_name()
                        .is_some_and(|name| name.eq_ignore_ascii_case("Content"))
                })
            });
        let profiles = crate::collision_profile::UCollisionProfile::load(content)
            .map_err(|e| format!("Scene collision profiles: {e}"))?;
        let mut card_queue =
            crate::mesh_card_build::FCardRepresentationAsyncQueue::from_content(content)
                .map_err(|e| format!("Configure source mesh distance fields: {e}"))?;
        let mut cache = BTreeMap::new();
        let mut materials = BTreeMap::new();
        let mut components = Vec::new();
        let mut unresolved = Vec::new();
        let mut templates = instance_data::FComponentTemplates::default();
        let mut text_proxy = crate::text_render::FTextRenderSceneProxy::default();
        if let Some(level) = &world.persistent_level {
            unresolved.extend_from_slice(&level.component_errors);
        }
        for (i, a) in world.actors.iter().enumerate() {
            components.push(None);
            let attached = world
                .persistent_level
                .as_ref()
                .and_then(|level| level.attached.get(&i))
                .filter(|_| mode == EMeshView::Source);
            let root = if let Some(level) = &world.persistent_level {
                level.meshes.get(&i).cloned()
            } else if a.class == "StaticMeshActor" {
                let source = world
                    .source
                    .get(i)
                    .and_then(|&j| assets.get(j))
                    .ok_or("Missing actor package")?;
                UStaticMeshComponent::read(&source.path, a.guid)
                    .map_err(|e| format!("Actor {} failed: {e}", a.label))?
            } else {
                None
            };
            let combined;
            let transform = world.transforms.get(i).ok_or("Missing actor transform")?;
            let mut nanite_ranges = Vec::new();
            let mut card_sources = Vec::new();
            let mut collision = FStaticMeshCollision::default();
            let mut has_procedural = false;
            let mut component_slots = BTreeMap::new();
            let mut terrain = None;
            let mut spline_sources = BTreeMap::new();
            let mut custom_rows = Vec::new();
            let mut card_count = 0usize;
            let mut fallback_cards = Vec::new();
            let labels = world
                .persistent_level
                .as_ref()
                .and_then(|level| level.text.get(&i))
                .filter(|_| mode == EMeshView::Source);
            let dynamic = world
                .persistent_level
                .as_ref()
                .and_then(|level| level.dynamic_materials.get(&i));
            let mut dynamic_slots = Vec::new();
            let mut section_custom_depth = Vec::new();
            let mut section_receives_decals = Vec::new();
            let mut section_transforms = Vec::new();
            let mut text_materials = BTreeMap::new();
            let mut text_sections = Vec::new();
            let landscape = matches!(a.class.as_str(), "Landscape" | "LandscapeStreamingProxy")
                && world.persistent_level.is_some()
                && mode == EMeshView::Source;
            let combined_actor = attached.is_some() || labels.is_some() || landscape;
            let (name, model, overrides) = if combined_actor {
                let children = attached.into_iter().flatten();
                let mut merged = instance_data::FActorMesh {
                    dynamic_materials: dynamic.cloned(),
                    ..Default::default()
                };
                if let Some(component) = &root {
                    Self::cache_geometry(
                        mode,
                        &component.mesh,
                        &mut cache,
                        &mut unresolved,
                        &resolve,
                    )
                    .map_err(|e| format!("Root {}: {e}", a.label))?;
                    if let Some(Some(Geometry::Source(mesh, slots, setup, nanite, settings))) =
                        cache.get(&component.mesh)
                    {
                        collision
                            .append(
                                merged.mesh.triangles.len(),
                                FComponentShape {
                                    export: component.export,
                                    instanced: false,
                                    responses: component.body.resolve(&profiles, "BlockAll"),
                                    setup,
                                    transforms: &[FTransform::identity()],
                                    triangles: mesh.triangles.len(),
                                },
                            )
                            .map_err(|e| format!("Root collision {}: {e}", a.label))?;
                        let start = merged.mesh.triangles.len();
                        let pose = if *nanite {
                            instance_data::FActorMesh::render_local(
                                *transform,
                                FTransform::identity(),
                            )
                            .map_err(|e| format!("Pack root {}: {e}", a.label))?
                        } else {
                            FTransform::identity()
                        };
                        let card_active = !mesh.triangles.is_empty()
                            && !pose.scale.iter().any(|v| v.abs() < 1e-8)
                            && (settings.build.max_lumen_mesh_cards > 0
                                || card_queue.has_distance_field());
                        let card_base = card_active.then(|| {
                            let base = card_count;
                            card_count += 1;
                            base
                        });
                        let root_group = merged.slots.len();
                        merged
                            .append_part(
                                (component.export, &component.root.name),
                                mesh,
                                settings.fallback.as_deref(),
                                slots,
                                &component.overrides,
                                &[pose],
                                &[],
                                card_base,
                            )
                            .map_err(|e| format!("Root {}: {e}", a.label))?;
                        merged.tag_sections(
                            root_group,
                            component.primitive.custom_depth_stencil(),
                            component.primitive.receives_decals,
                            *transform,
                        );
                        if card_active {
                            card_sources.push(FCardSource::new(
                                component.primitive,
                                false,
                                &component.mesh,
                                start..merged.mesh.triangles.len(),
                                &[pose],
                            ));
                        }
                        if *nanite {
                            nanite_ranges.push(start..merged.mesh.triangles.len());
                        }
                    }
                }
                if landscape {
                    let source = world
                        .source
                        .get(i)
                        .and_then(|&index| assets.get(index))
                        .ok_or("Missing landscape package")?;
                    let owner = world
                        .persistent_level
                        .as_ref()
                        .and_then(|l| l.actor_exports.get(i))
                        .ok_or("Missing landscape actor")?;
                    terrain = Some(Box::new(
                        merged
                            .append_landscape(&source.path, *owner, &mut collision, &profiles)
                            .map_err(|e| format!("Landscape {}: {e}", a.label))?,
                    ));
                }
                for child in children {
                    if let Some(component) = &child.procedural {
                        let mut proxy = component.scene_proxy();
                        if proxy.mesh.triangles.is_empty() {
                            continue;
                        }
                        let [pose] = child.instances.as_slice() else {
                            return Err(format!(
                                "Invalid procedural transform count on {}",
                                child.name
                            ));
                        };
                        let first = merged.mesh.triangles.len();
                        collision
                            .procedural(
                                first,
                                child.export,
                                *pose,
                                child.body.resolve(&profiles, "BlockAll"),
                                component.use_complex_as_simple,
                                &proxy.spans,
                            )
                            .map_err(|e| format!("Procedural collision {}: {e}", child.name))?;
                        collision
                            .attach_convex(child.export, *pose, &child.hulls)
                            .map_err(|e| format!("Body {}: {e}", child.name))?;
                        let slots = proxy
                            .mesh
                            .materials
                            .iter()
                            .map(|name| FStaticMaterial {
                                name: name.clone(),
                                imported_name: name.clone(),
                                interface: None,
                            })
                            .collect::<Vec<_>>();
                        proxy.mesh.colors = proxy.colors;
                        merged
                            .append(
                                (child.export, &child.name),
                                &proxy.mesh,
                                &slots,
                                child.overrides.as_deref().unwrap_or_default(),
                                &child.instances,
                                &[],
                            )
                            .map_err(|e| format!("Procedural surface {}: {e}", child.name))?;
                        has_procedural |= merged.mesh.triangles.len() > first;
                        continue;
                    }
                    let (path, bindings, body, spline, primitive) =
                        match templates.resolve(child, &resolve) {
                            Ok(Some(value)) => value,
                            Ok(None) => continue,
                            Err(error) => {
                                unresolved.push(format!("{}.{}: {error}", a.label, child.name));
                                continue;
                            }
                        };
                    if !primitive.visible {
                        continue;
                    }
                    Self::cache_geometry(mode, &path, &mut cache, &mut unresolved, &resolve)
                        .map_err(|e| format!("Child {}: {e}", child.name))?;
                    if let Some(Some(Geometry::Source(mesh, slots, setup, nanite, settings))) =
                        cache.get(&path)
                    {
                        let deformed;
                        let deforming = spline.is_some();
                        let mesh = if let Some(params) = spline {
                            let desc=crate::spline_mesh_scene_proxy_desc::FSplineMeshSceneProxyDesc::new(&params,mesh).map_err(|e|format!("Spline {} bounds: {e}",child.name))?;
                            deformed = desc
                                .deform(mesh)
                                .map_err(|e| format!("Deform {}: {e}", child.name))?;
                            spline_sources.insert(
                                child.export,
                                spline_motion::FSplineMeshSource {
                                    component: params,
                                    mesh: mesh.as_ref().clone(),
                                },
                            );
                            &deformed
                        } else {
                            mesh
                        };
                        collision
                            .append(
                                merged.mesh.triangles.len(),
                                FComponentShape {
                                    export: child.export,
                                    instanced: child.instanced,
                                    responses: body.resolve(&profiles, "BlockAll"),
                                    setup,
                                    transforms: &child.instances,
                                    triangles: mesh.triangles.len(),
                                },
                            )
                            .map_err(|e| format!("Collision {}.{}: {e}", a.label, child.name))?;
                        let start = merged.mesh.triangles.len();
                        let render_instances;
                        let poses = if *nanite {
                            render_instances = child
                                .instances
                                .iter()
                                .map(|&local| {
                                    instance_data::FActorMesh::render_local(*transform, local)
                                })
                                .collect::<Result<Vec<_>, _>>()
                                .map_err(|e| format!("Pack {}.{}: {e}", a.label, child.name))?;
                            &render_instances
                        } else {
                            &child.instances
                        };
                        let active_poses = poses
                            .iter()
                            .filter(|pose| !pose.scale.iter().any(|v| v.abs() < 1e-8))
                            .count();
                        let card_active = !deforming
                            && active_poses > 0
                            && !mesh.triangles.is_empty()
                            && (settings.build.max_lumen_mesh_cards > 0
                                || card_queue.has_distance_field());
                        let card_base = card_active.then(|| {
                            let base = card_count;
                            card_count += active_poses;
                            base
                        });
                        let child_group = merged.slots.len();
                        merged
                            .append_part(
                                (child.export, &child.name),
                                mesh,
                                (!deforming)
                                    .then_some(settings.fallback.as_deref())
                                    .flatten(),
                                slots,
                                &bindings,
                                poses,
                                &child.custom_data,
                                card_base,
                            )
                            .map_err(|e| format!("{}.{}: {e}", a.label, child.name))?;
                        let child_world = if poses.len() == 1 {
                            transform.child(poses[0], [false; 3])
                        } else {
                            *transform
                        };
                        merged.tag_sections(
                            child_group,
                            primitive.custom_depth_stencil(),
                            primitive.receives_decals,
                            child_world,
                        );
                        if card_active {
                            card_sources.push(FCardSource::new(
                                primitive,
                                child.instanced,
                                &path,
                                start..merged.mesh.triangles.len(),
                                poses,
                            ));
                        }
                        if *nanite {
                            nanite_ranges.push(start..merged.mesh.triangles.len());
                        }
                    }
                }
                for label in labels.into_iter().flatten() {
                    let batches = templates
                        .text(label, &resolve)
                        .and_then(|properties| text_proxy.build(&properties, &resolve));
                    match batches {
                        Err(e) => unresolved.push(format!("{}.{}: {e}", a.label, label.name)),
                        Ok(batches) => {
                            for batch in batches {
                                let index = merged.mesh.materials.len();
                                let first = merged.mesh.triangles.len();
                                let slot = FStaticMaterial {
                                    name: batch.path.clone(),
                                    imported_name: batch.path.clone(),
                                    interface: Some(batch.path),
                                };
                                merged
                                    .append(
                                        (0, &label.name),
                                        &batch.mesh,
                                        &[slot],
                                        &[],
                                        &[label.relative],
                                        &[],
                                    )
                                    .map_err(|e| format!("Text {}.{}: {e}", a.label, label.name))?;
                                if merged.mesh.materials.len() > index {
                                    text_sections.push(text_motion::FTextSection::new(
                                        label,
                                        index,
                                        first,
                                        batch.layout,
                                        *transform,
                                    ));
                                    text_materials.insert(index, batch.resource);
                                }
                            }
                        }
                    }
                }
                if merged.mesh.triangles.is_empty() && text_sections.is_empty() {
                    continue;
                }
                component_slots = merged.component_slots;
                dynamic_slots = merged.dynamic_slots;
                custom_rows = merged.custom_rows;
                section_custom_depth = merged.section_custom_depth;
                section_receives_decals = merged.section_receives_decals;
                section_transforms = merged.section_transforms;
                fallback_cards = merged.fallback_cards;
                let render_data = FStaticMeshRenderData {
                    fallback: merged.fallback.map(Box::new),
                    ..Default::default()
                };
                combined = Geometry::Source(
                    Box::new(merged.mesh),
                    merged.slots,
                    Default::default(),
                    false,
                    Box::new(render_data),
                );
                (a.label.clone(), &combined, merged.overrides)
            } else if let Some(component) = &root {
                Self::cache_geometry(mode, &component.mesh, &mut cache, &mut unresolved, &resolve)
                    .map_err(|e| format!("Mesh {}: {e}", a.label))?;
                let Some(model) = cache
                    .get(&component.mesh)
                    .ok_or("Missing mesh cache entry")?
                else {
                    continue;
                };
                if let Geometry::Source(mesh, _, setup, _, _) = model {
                    collision
                        .append(
                            0,
                            FComponentShape {
                                export: component.export,
                                instanced: false,
                                responses: component.body.resolve(&profiles, "BlockAll"),
                                setup,
                                transforms: &[FTransform::identity()],
                                triangles: mesh.triangles.len(),
                            },
                        )
                        .map_err(|e| format!("Actor collision {}: {e}", a.label))?;
                }
                if let Some(slots) = dynamic.and_then(|items| items.get(&component.root.name)) {
                    dynamic_slots = (0..component.overrides.len())
                        .map(|index| slots.get(&index).copied())
                        .collect();
                }
                (component.mesh.clone(), model, component.overrides.clone())
            } else {
                if a.class == "StaticMeshActor" {
                    unresolved.push(a.label.clone());
                }
                continue;
            };
            components[i] = match model {
                Geometry::Collision(body) => FStaticMeshInstance::build(name, body, *transform),
                Geometry::Source(mesh, slots, _, nanite, settings) => {
                    let render = if *nanite {
                        instance_data::FActorMesh::render_pose(*transform)
                            .map_err(|e| format!("Pack static mesh {}: {e}", a.label))?
                    } else {
                        *transform
                    };
                    let mut instance =
                        FStaticMeshInstance::from_source(name, mesh, render, text_sections)
                            .map_err(|e| format!("Source transform failed: {e}"))?;
                    if *nanite {
                        nanite_ranges.push(0..mesh.triangles.len());
                    }
                    instance.nanite_ranges = nanite_ranges;
                    if let Some(fb) = settings.fallback.as_deref() {
                        instance.fallback = Some(Box::new(
                            nanite_data::FStaticMeshFallback::from_source(
                                fb,
                                render,
                                fallback_cards,
                            )
                            .map_err(|e| format!("Transform fallback mesh {}: {e}", a.label))?,
                        ));
                    }
                    instance
                        .bind_instance_sections(
                            slots,
                            &overrides,
                            default_surface,
                            &custom_rows,
                            |group, slot, material, custom| {
                                let dynamic_id =
                                    slot.and_then(|i| dynamic_slots.get(i).copied().flatten());
                                if let Some(resource) = text_materials.get(&group) {
                                    return Ok(resource.clone());
                                }
                                materials
                                    .entry((
                                        material.to_owned(),
                                        dynamic_id,
                                        custom.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                                    ))
                                    .or_insert_with(|| {
                                        let path = resolve(material)
                                            .map_err(|e| format!("Material lookup failed: {e}"))?
                                            .ok_or_else(|| {
                                                format!("Missing material {material}")
                                            })?;
                                        if let Some(id) = dynamic_id {
                                            let values = world
                                                .persistent_level
                                                .as_ref()
                                                .and_then(|level| level.material_instances.get(&id))
                                                .ok_or_else(|| {
                                                    format!("Missing serialized MID {id}")
                                                })?;
                                            return FMaterialGraph::dynamic_surface(
                                                &path, custom, material, values, &resolve,
                                            )
                                            .map_err(|e| format!("Compile MID {material}: {e}"));
                                        }
                                        let graph = FMaterialGraph::load_instance(
                                            &path,
                                            custom,
                                            Some(material),
                                            &resolve,
                                        )
                                        .map_err(|e| format!("{material} failed: {e}"))?;
                                        graph.surface
                                    })
                                    .clone()
                            },
                        )
                        .map_err(|e| format!("Bind sections for {}: {e}", a.label))?;
                    collision
                        .refit(*transform)
                        .map_err(|e| format!("Collision pose {}: {e}", a.label))?;
                    instance.collision = Some(Box::new(collision));
                    if component_slots.is_empty()
                        && let Some(component) = &root
                    {
                        for index in 0..slots.len() {
                            component_slots.insert((component.export, index), vec![index]);
                        }
                    }
                    if has_procedural {
                        instance.procedural_source = Some(mesh.clone())
                    }
                    instance.component_materials.slots = component_slots;
                    instance.landscape = terrain;
                    instance.spline_sources = spline_sources;
                    if combined_actor {
                        for source in card_sources {
                            let Some(Some(Geometry::Source(asset, source_slots, _, _, build))) =
                                cache.get(&source.path)
                            else {
                                return Err(format!("Missing Lumen source mesh {}", source.path));
                            };
                            card_queue
                                .enqueue(
                                    source,
                                    asset,
                                    &mut instance,
                                    render,
                                    build,
                                    crate::mesh_card_build::FCardSourceMaterials {
                                        slots: source_slots,
                                        resolve: &resolve,
                                    },
                                )
                                .map_err(|e| {
                                    format!("Build component cards on {}: {e}", a.label)
                                })?;
                        }
                    } else {
                        let prim = root.as_ref().map(|c| c.primitive).unwrap_or_else(
                            crate::primitive_component::UPrimitiveComponent::mesh_defaults,
                        );
                        instance.allow_cull_distance_volume = prim.allow_cull_distance_volume;
                        instance.static_mobility =
                            prim.mobility == crate::scene_component::EComponentMobility::Static;
                        instance.ld_max_draw_distance = prim.ld_max_draw_distance;
                        instance.max_draw_distance = if prim.cached_max_draw_distance > 0. {
                            prim.cached_max_draw_distance
                        } else if prim.ld_max_draw_distance > 0. {
                            prim.ld_max_draw_distance
                        } else {
                            f32::MAX
                        };
                        instance.custom_depth_stencil = root
                            .as_ref()
                            .and_then(|c| c.primitive.custom_depth_stencil());
                        instance.receives_decals =
                            root.as_ref().is_none_or(|c| c.primitive.receives_decals);
                        let source = FCardSource::new(
                            root.as_ref()
                                .map(|component| component.primitive)
                                .unwrap_or_else(
                                    crate::primitive_component::UPrimitiveComponent::mesh_defaults,
                                ),
                            false,
                            &instance.package,
                            0..mesh.triangles.len(),
                            &[FTransform::identity()],
                        );
                        card_queue
                            .enqueue(
                                source,
                                mesh,
                                &mut instance,
                                render,
                                settings,
                                crate::mesh_card_build::FCardSourceMaterials {
                                    slots,
                                    resolve: &resolve,
                                },
                            )
                            .map_err(|e| format!("Build asset cards on {}: {e}", a.label))?;
                    }
                    for section in &mut instance.sections {
                        section.dynamic_material = section
                            .material_index
                            .and_then(|i| dynamic_slots.get(i).copied().flatten());
                        section.custom_depth_stencil = section_custom_depth
                            .get(section.polygon_group)
                            .copied()
                            .flatten()
                            .or(instance.custom_depth_stencil);
                        section.receives_decals = section_receives_decals
                            .get(section.polygon_group)
                            .copied()
                            .unwrap_or(instance.receives_decals);
                        section.world_transform = section_transforms
                            .get(section.polygon_group)
                            .copied()
                            .flatten();
                    }
                    Ok(Some(instance))
                }
            }
            .map_err(|e| format!("{} geometry failed: {e}", a.label))?;
            if let Some(instance) = &mut components[i] {
                instance.root = root.map(|component| component.root);
            }
        }
        Ok(Self {
            mode,
            components,
            unresolved,
        })
    }

    /// Count the indexed faces across all loaded instances.
    pub fn triangles(&self) -> usize {
        self.components
            .iter()
            .flatten()
            .map(|c| c.faces.len())
            .sum()
    }
}
