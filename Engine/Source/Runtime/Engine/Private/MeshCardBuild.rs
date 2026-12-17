use crate::mesh::{FMeshDescription, FStaticMeshInstance, Triangle};
use crate::primitive_scene_proxy::FPrimitiveSceneProxy;
use crate::static_material::{FMeshMaterialKey, FMeshSectionInfo};
use mesh_utilities::{FClusteringParams, FDistanceFieldBuildSettings};
use render_assets::distance_field_volume_data::FDistanceFieldVolumeData;
use render_assets::mesh_card_representation::FCardRepresentationData;
use render_core::vertex::FRayTracingGeometrySegmentFlags;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use ue_core::transform::FTransform;

#[derive(Clone, Copy)]
struct FMeshDataSection {
    policy: FMeshSectionInfo,
    two_sided: bool,
    opaque: bool,
}

impl FMeshDataSection {
    /// Carry visibility independently of material blend mode and distance field participation.
    fn segment(self) -> FRayTracingGeometrySegmentFlags {
        FRayTracingGeometrySegmentFlags::new(
            self.policy.visible_in_ray_tracing,
            self.policy.cast_shadow,
            self.policy.force_opaque,
        )
    }
}

#[derive(Default)]
pub(crate) struct FCardRepresentationAsyncQueue {
    pending: BTreeMap<[u8; 32], Arc<FAsyncCardRepresentationTask>>,
    material_sides: std::collections::HashMap<String, (bool, bool)>,
    distance_field: Option<FDistanceFieldBuildSettings>,
}

struct FGenerateCardMeshContext {
    faces: Arc<[Triangle]>,
    flags: Arc<[bool]>,
    included: Vec<bool>,
    budget: usize,
    distance_field: Option<FDistanceFieldBuildSettings>,
}

struct FDistanceFieldSource {
    faces: Arc<[Triangle]>,
    flags: Arc<[bool]>,
    opaque: Vec<bool>,
    settings: FDistanceFieldBuildSettings,
}

pub(crate) struct FAsyncCardRepresentationTask {
    ray_tracing: crate::mesh::FPositionVertexBuffer,
    fallback_ray_tracing: Option<crate::mesh::FPositionVertexBuffer>,
    segments: Box<[FRayTracingGeometrySegmentFlags]>,
    bounds: ue_core::box_sphere_bounds::FBoxSphereBounds,
    render_box: [[f32; 3]; 2],
    volume_source: Mutex<Option<FDistanceFieldSource>>,
    volume: OnceLock<Result<Option<Arc<FDistanceFieldVolumeData>>, String>>,
    source: Mutex<Option<FGenerateCardMeshContext>>,
    data: OnceLock<Result<FCardRepresentationData, String>>,
}

pub(crate) struct FMeshCardBuild {
    component_end: bool,
    pub(crate) proxy: FPrimitiveSceneProxy,
    opaque_or_masked: bool,
    task: Arc<FAsyncCardRepresentationTask>,
    resource: Arc<str>,
    pub range: std::ops::Range<usize>,
    pub local: FTransform,
    pub transform: FTransform,
}

impl FMeshCardBuild {
    /// Return component bounding sphere transformed to world space and scaled by proxy bounds.
    pub(crate) fn bounds(&self) -> ue_core::box_sphere_bounds::FBoxSphereBounds {
        self.task
            .bounds
            .transform_by(self.transform)
            .scaled(self.proxy.bounds_scale)
    }
}

/// Per-instance raster decisions shared by the material and depth processors.
#[derive(Clone, Copy)]
pub struct FMeshBatchRasterPolicy {
    pub reverse: bool,
    pub negative_determinant: bool,
    pub main_pass: bool,
    pub capture: bool,
    pub cast_shadow: bool,
    pub force_two_sided_shadow: bool,
}

/// Preserve asset coordinates and instance ordering across merged draw sections.
pub(crate) struct FCardSource {
    proxy: FPrimitiveSceneProxy,
    pub path: String,
    pub range: std::ops::Range<usize>,
    pub poses: Vec<FTransform>,
}

pub(crate) struct FCardSourceMaterials<'a> {
    pub slots: &'a [crate::static_material::FStaticMaterial],
    pub resolve: &'a dyn Fn(&str) -> Result<Option<std::path::PathBuf>, String>,
}

impl FCardSource {
    /// Collect the nondegenerate transforms actually submitted by the component.
    pub fn new(
        component: crate::primitive_component::UPrimitiveComponent,
        instanced: bool,
        path: &str,
        range: std::ops::Range<usize>,
        poses: &[FTransform],
    ) -> Self {
        Self {
            proxy: FPrimitiveSceneProxy {
                instanced,
                ..component.into()
            },
            path: path.to_owned(),
            range,
            poses: poses
                .iter()
                .copied()
                .filter(|pose| !pose.scale.iter().any(|v| v.abs() < 1e-8))
                .collect(),
        }
    }
}

impl FCardRepresentationAsyncQueue {
    /// Report whether asset loading should prepare mesh distance fields and card metadata.
    pub(crate) fn has_distance_field(&self) -> bool {
        self.distance_field.is_some()
    }

    /// Resolve the project settings once for all meshes in a scene.
    pub fn from_content(content: Option<&std::path::Path>) -> Result<Self, String> {
        let Some(root) = content.and_then(std::path::Path::parent) else {
            return Ok(Self::default());
        };
        let Some(config) =
            ue_core::config::FConfigFile::optional(&root.join("Config/DefaultEngine.ini"))
                .map_err(|e| format!("Load distance field settings: {e}"))?
        else {
            return Ok(Self::default());
        };
        let section = "/Script/Engine.RendererSettings";
        let value = |name: &str| {
            config
                .values(section, name)
                .last()
                .map(|s| s.trim().to_owned())
        };
        match value("r.GenerateMeshDistanceFields")
            .map(|s| s.to_ascii_lowercase())
            .as_deref()
        {
            None | Some("0" | "false") => return Ok(Self::default()),
            Some("1" | "true") => {}
            Some(flag) => return Err(format!("Invalid mesh distance field switch {flag}")),
        }
        let mut settings = FDistanceFieldBuildSettings::default();
        if let Some(density) = value("r.DistanceFields.DefaultVoxelDensity") {
            settings.voxel_density = density
                .parse()
                .map_err(|e| format!("Parse voxel density {density}: {e}"))?;
        }
        if let Some(resolution) = value("r.DistanceFields.MaxPerMeshResolution") {
            settings.max_per_mesh_resolution = resolution
                .parse()
                .map_err(|e| format!("Parse distance field size {resolution}: {e}"))?;
        }
        Ok(Self {
            distance_field: Some(settings),
            ..Self::default()
        })
    }

    /// Resolve a shared asset material once across all sections using it.
    fn section_material(
        &mut self,
        material: Option<&str>,
        resolve: &dyn Fn(&str) -> Result<Option<std::path::PathBuf>, String>,
    ) -> Result<(bool, bool), String> {
        let Some(path) = material else {
            return Ok((false, true));
        };
        if let Some(&cached) = self.material_sides.get(path) {
            return Ok(cached);
        }
        let flags =
            match resolve(path).map_err(|e| format!("Find mesh card material {path}: {e}"))? {
                Some(file) => crate::material_input::FMaterialGraph::mesh_card_material_flags(
                    &file, path, resolve,
                )
                .map_err(|e| format!("Decode material {path}: {e}"))?,
                None => (false, true),
            };
        self.material_sides.insert(path.to_owned(), flags);
        Ok(flags)
    }

    /// Use static mesh slot materials before any per-component overrides are applied.
    fn material_flags(
        &mut self,
        mesh: &FMeshDescription,
        slots: &[crate::static_material::FStaticMaterial],
        sections: &crate::static_material::FMeshSectionInfoMap,
        resolve: &dyn Fn(&str) -> Result<Option<std::path::PathBuf>, String>,
    ) -> Result<Vec<FMeshDataSection>, String> {
        let mut groups = Vec::with_capacity(mesh.materials.len().max(1));
        for group in 0..mesh.materials.len().max(1) {
            let name = mesh.materials.get(group).map_or("", String::as_str);
            let section = u16::try_from(group)
                .map_err(|e| format!("Mesh section {group} exceeds the LOD key: {e}"))?;
            let key = FMeshMaterialKey::new(0, section);
            let policy = sections.get(key);
            let material = if sections.find(key).is_some() {
                usize::try_from(policy.material_index)
                    .ok()
                    .and_then(|i| slots.get(i))
                    .and_then(|slot| slot.interface.as_deref())
            } else {
                crate::static_material::FStaticMaterial::resolve(slots, &[], name)
            };
            let (two_sided, opaque) = self
                .section_material(material, resolve)
                .map_err(|e| format!("Read card section {group}: {e}"))?;
            groups.push(FMeshDataSection {
                policy,
                two_sided,
                opaque,
            });
        }
        if mesh.polygon_groups.is_empty() {
            return Ok(vec![groups[0]; mesh.triangles.len()]);
        }
        mesh.polygon_groups
            .iter()
            .map(|&group| {
                groups.get(group).copied().ok_or_else(|| {
                    format!("Mesh card group {group} exceeds {} slots", groups.len())
                })
            })
            .collect()
    }

    /// Test only material sections intersecting this source instance.
    fn is_opaque_or_masked(instance: &FStaticMeshInstance, range: &std::ops::Range<usize>) -> bool {
        use crate::material_compiler::EBlendMode;
        if instance.sections().is_empty() {
            let blend = instance
                .resource()
                .and_then(|s| s.program.as_ref())
                .map(|p| p.blend)
                .unwrap_or_default();
            return matches!(blend, EBlendMode::Opaque | EBlendMode::Masked { .. });
        }
        instance.sections().iter().any(|section| {
            let indices = section.triangles();
            let first = indices.partition_point(|i| *i < range.start);
            if indices.get(first).is_none_or(|&i| i >= range.end) {
                return false;
            }
            let blend = section
                .surface
                .as_ref()
                .and_then(|s| s.as_ref().ok())
                .and_then(|material| material.program.as_ref())
                .map(|program| program.blend)
                .unwrap_or_default();
            matches!(blend, EBlendMode::Opaque | EBlendMode::Masked { .. })
        })
    }

    /// Keep hardware visibility aligned with render triangles even when cards use a different LOD.
    fn segments(flags: &[FMeshDataSection]) -> Vec<FRayTracingGeometrySegmentFlags> {
        if flags.iter().all(|f| f.segment().bits() == 0) {
            return Vec::new();
        }
        flags.iter().map(|f| f.segment()).collect()
    }

    /// Compute the content hash separating representation tasks by mesh, fallback, and material policy.
    fn task_cache_key(
        path: &str,
        render: &crate::mesh::FStaticMeshRenderData,
        budget: usize,
        distance_field: Option<FDistanceFieldBuildSettings>,
        segments: &[FRayTracingGeometrySegmentFlags],
        channels: &[&[bool]],
    ) -> [u8; 32] {
        let mut key = blake3::Hasher::new();
        if let Some(bounds) = render.bounds {
            for v in bounds[0].mesh_data_box().into_iter().flatten() {
                key.update(&v.to_le_bytes());
            }
        }
        if let Some(field) = distance_field {
            key.update(&field.resolution_scale.to_le_bytes());
            key.update(&field.voxel_density.to_le_bytes());
            key.update(&field.max_per_mesh_resolution.to_le_bytes());
        }
        key.update(&budget.to_le_bytes());
        key.update(&[u8::from(render.fallback.is_some())]);
        key.update(&channels[0].len().to_le_bytes());
        key.update(&(path.len() as u64).to_le_bytes());
        key.update(path.as_bytes());
        key.update(&segments.len().to_le_bytes());
        for segment in segments {
            key.update(&segment.bits().to_le_bytes());
        }
        for channel in channels {
            for word in channel.chunks(64) {
                let bits = word
                    .iter()
                    .enumerate()
                    .fold(0u64, |bits, (i, &flag)| bits | (u64::from(flag) << i));
                key.update(&bits.to_le_bytes());
            }
        }
        key.finalize().into()
    }

    /// Share the immutable source by path, build settings and effective material sidedness.
    fn task(
        &mut self,
        path: &str,
        mesh: &FMeshDescription,
        render: &crate::mesh::FStaticMeshRenderData,
        material_flags: Vec<FMeshDataSection>,
        segments: Vec<FRayTracingGeometrySegmentFlags>,
    ) -> Result<Arc<FAsyncCardRepresentationTask>, String> {
        let base = mesh;
        let mesh = render.high_resolution.as_deref().unwrap_or(base);
        let settings = &render.build;
        let mut flags = Vec::with_capacity(material_flags.len());
        let mut opaque = Vec::with_capacity(material_flags.len());
        let mut included = Vec::with_capacity(material_flags.len());

        for section in material_flags {
            let enabled = section.policy.affect_distance_field_lighting;
            flags.push(section.two_sided || settings.generate_distance_field_as_if_two_sided);
            included.push(enabled);
            opaque.push(section.opaque && enabled);
        }
        let budget = settings.max_lumen_mesh_cards;
        let distance_field = self.distance_field.map(|base| FDistanceFieldBuildSettings {
            resolution_scale: settings.distance_field_resolution_scale,
            ..base
        });
        let key = Self::task_cache_key(
            path,
            render,
            budget,
            distance_field,
            &segments,
            &[&flags, &opaque, &included],
        );
        if let Some(task) = self.pending.get(&key) {
            return Ok(Arc::clone(task));
        }
        let ray_tracing = crate::mesh::FPositionVertexBuffer::from_mesh_description(base)
            .map_err(|e| format!("Prepare local ray tracing LOD for {path}: {e}"))?;
        let fallback_ray_tracing = render
            .fallback
            .as_deref()
            .map(crate::mesh::FPositionVertexBuffer::from_mesh_description)
            .transpose()
            .map_err(|e| format!("Prepare fallback ray tracing LOD for {path}: {e}"))?;
        let positions = render
            .source_positions
            .as_deref()
            .unwrap_or(&mesh.positions);
        let [local, bounds] = render.bounds.unwrap_or_else(|| {
            [ue_core::box_sphere_bounds::FBoxSphereBounds::from_points(positions); 2]
        });
        let faces: Arc<[Triangle]> = mesh
            .triangles
            .iter()
            .map(|face| face.map(|i| positions[i]))
            .collect();
        let flags: Arc<[bool]> = flags.into();
        let volume_source = distance_field
            .filter(|s| s.resolution_scale > 0.)
            .map(|settings| FDistanceFieldSource {
                faces: Arc::clone(&faces),
                flags: Arc::clone(&flags),
                opaque,
                settings,
            });
        let task = Arc::new(FAsyncCardRepresentationTask {
            ray_tracing,
            fallback_ray_tracing,
            segments: segments.into_boxed_slice(),
            bounds,
            render_box: local.mesh_data_box(),
            volume_source: Mutex::new(volume_source),
            volume: OnceLock::new(),
            source: Mutex::new(Some(FGenerateCardMeshContext {
                faces,
                flags,
                included,
                budget,
                distance_field,
            })),
            data: OnceLock::new(),
        });
        self.pending.insert(key, Arc::clone(&task));
        Ok(task)
    }

    /// Resolve each source instance against its original triangle interval after material assignment.
    pub fn enqueue(
        &mut self,
        source: FCardSource,
        mesh: &FMeshDescription,
        instance: &mut FStaticMeshInstance,
        parent: FTransform,
        render: &crate::mesh::FStaticMeshRenderData,
        materials: FCardSourceMaterials<'_>,
    ) -> Result<(), String> {
        let budget = render.build.max_lumen_mesh_cards;
        let count = mesh.triangles.len();
        if count == 0 || (budget == 0 && self.distance_field.is_none()) {
            return Ok(());
        }
        if count.checked_mul(source.poses.len()) != Some(source.range.len())
            || source.range.end > instance.faces.len()
        {
            return Err(format!(
                "Invalid card ranges for {} with {} poses and {count} faces",
                source.path,
                source.poses.len()
            ));
        }
        if instance
            .card_build
            .last()
            .is_some_and(|prior| prior.range.end > source.range.start)
        {
            return Err(format!("Overlapping component ranges for {}", source.path));
        }
        let resource = Arc::<str>::from(source.path.as_str());
        let derived = render.high_resolution.as_deref().unwrap_or(mesh);
        let flags = self
            .material_flags(
                derived,
                materials.slots,
                &render.sections,
                materials.resolve,
            )
            .map_err(|e| format!("Build card sections for {}: {e}", source.path))?;
        if flags.len() != derived.triangles.len() {
            return Err(format!(
                "Mesh {} has {} section records for {} derived faces",
                source.path,
                flags.len(),
                derived.triangles.len()
            ));
        }
        let segments = if render.high_resolution.is_some() {
            let base = self
                .material_flags(mesh, materials.slots, &render.sections, materials.resolve)
                .map_err(|e| format!("Read base ray tracing sections for {}: {e}", source.path))?;
            Self::segments(&base)
        } else {
            Self::segments(&flags)
        };
        let task = self
            .task(&source.path, mesh, render, flags, segments)
            .map_err(|e| format!("Prepare mesh representation for {}: {e}", source.path))?;
        let mut first = source.range.start;
        let mut proxy = source.proxy;
        proxy
            .distance_field_self_shadow_bias
            .get_or_insert(render.distance_field_self_shadow_bias.max(0.));
        let mut poses = source.poses.into_iter().peekable();
        while let Some(pose) = poses.next() {
            let range = first..first + count;

            let opaque_or_masked = Self::is_opaque_or_masked(instance, &range);
            instance.card_build.push(FMeshCardBuild {
                component_end: poses.peek().is_none(),
                proxy,
                resource: resource.clone(),
                opaque_or_masked,
                task: Arc::clone(&task),
                range,
                local: pose,
                transform: parent.child(pose, [false; 3]),
            });
            first += count;
        }
        Ok(())
    }
}
impl FAsyncCardRepresentationTask {
    /// Resolve the immutable sparse volume once across all component instances and card tasks.
    fn distance_field(&self) -> Result<Option<&Arc<FDistanceFieldVolumeData>>, String> {
        self.volume
            .get_or_init(|| {
                let Some(source) = self
                    .volume_source
                    .lock()
                    .map_err(|e| format!("Lock distance field geometry: {e}"))?
                    .take()
                else {
                    return Ok(None);
                };
                let bounds = self.render_box;
                source
                    .settings
                    .generate_signed_distance_field_volume_data(
                        bounds,
                        &source.faces,
                        &source.flags,
                        &source.opaque,
                    )
                    .map(|v| v.map(Arc::new))
                    .map_err(|e| format!("Build static mesh distance field: {e}"))
            })
            .as_ref()
            .map(Option::as_ref)
            .map_err(|e| format!("Resolve mesh volume: {e}"))
    }

    /// Resolve a source once even when multiple material sections request it concurrently.
    fn resolve(&self) -> Result<&FCardRepresentationData, String> {
        self.data
            .get_or_init(|| {
                let FGenerateCardMeshContext {
                    faces,
                    flags,
                    included,
                    budget,
                    distance_field,
                } = self
                    .source
                    .lock()
                    .map_err(|e| format!("Lock card input: {e}"))?
                    .take()
                    .ok_or("Missing card input")?;
                let params = FClusteringParams {
                    max_lumen_mesh_cards: budget,
                    min_density: 0.2,
                    normal_threshold: 0.25,
                };
                params
                    .build_with_sections(&faces, &flags, &included, distance_field, self.render_box)
                    .map_err(|e| format!("Build mesh card representation: {e}"))
            })
            .as_ref()
            .map_err(|e| format!("Resolve derived representation: {e}"))
    }
}

impl FStaticMeshInstance {
    /// Dispatch distinct source builds concurrently without reordering draw or card indices.
    pub fn prepare_mesh_cards<'a>(
        instances: impl Iterator<Item = (&'a Self, usize)>,
    ) -> Result<(), String> {
        let mut seen = std::collections::BTreeSet::new();
        let mut pending = Vec::new();
        for (mesh, index) in instances {
            let build = mesh
                .card_build
                .get(index)
                .ok_or_else(|| format!("Missing card build {index} for {}", mesh.package))?;
            if build.task.data.get().is_none() && seen.insert(Arc::as_ptr(&build.task)) {
                pending.push((build.task.as_ref(), mesh.package.as_str()));
            }
        }
        if pending.len() < 2 {
            return Ok(());
        }
        let next = AtomicUsize::new(0);
        let workers = std::thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(1)
            .min(pending.len());
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(workers);
            for _ in 0..workers {
                let handle = std::thread::Builder::new()
                    .spawn_scoped(scope, || {
                        while let Some((task, name)) =
                            pending.get(next.fetch_add(1, Ordering::Relaxed))
                        {
                            task.resolve()
                                .map_err(|e| format!("Generate mesh cards for {name}: {e}"))?;
                        }
                        Ok::<(), String>(())
                    })
                    .map_err(|e| format!("Start mesh card worker: {e}"))?;
                handles.push(handle);
            }
            for handle in handles {
                handle
                    .join()
                    .map_err(|_| "Mesh card worker panicked")?
                    .map_err(|e| format!("Finish mesh card worker: {e}"))?;
            }
            Ok(())
        })
    }

    /// Translate a flattened component triangle back to its source policy.
    pub(crate) fn card_segment_flags(
        &self,
        instance: usize,
        face: usize,
    ) -> FRayTracingGeometrySegmentFlags {
        let Some(source) = self.card_build.get(instance) else {
            return FRayTracingGeometrySegmentFlags::default();
        };
        face.checked_sub(source.range.start)
            .and_then(|local| source.task.segments.get(local))
            .copied()
            .unwrap_or_default()
    }

    /// Resolve material segment flags for a fallback face using its owning card interval.
    pub(crate) fn fallback_segment_flags(
        &self,
        instance: usize,
        group: usize,
    ) -> FRayTracingGeometrySegmentFlags {
        let Some(source) = self.card_build.get(instance) else {
            return FRayTracingGeometrySegmentFlags::default();
        };
        let primary_face = if self.sections().is_empty() {
            Some(source.range.start)
        } else {
            self.sections()
                .iter()
                .find(|s| s.polygon_group == group)
                .and_then(|section| {
                    let tris = section.triangles();
                    let pos = tris.partition_point(|&face| face < source.range.start);
                    tris.get(pos)
                        .copied()
                        .filter(|&face| face < source.range.end)
                })
        };
        primary_face
            .map(|face| self.card_segment_flags(instance, face))
            .unwrap_or_default()
    }

    /// Return the first primary triangle covered by the given card instance.
    pub fn card_start(&self, instance: usize) -> Option<usize> {
        self.card_build.get(instance).map(|build| build.range.start)
    }

    /// Resolve instance winding and independent card and shadow participation once per source face.
    pub fn raster_policy(
        &self,
        instance: usize,
        triangle: usize,
    ) -> Option<FMeshBatchRasterPolicy> {
        let source = self.card_build.get(instance)?;
        if !source.range.contains(&triangle) {
            return None;
        }
        let proxy = source.proxy;
        let negative = source.transform.scale.into_iter().product::<f64>() < 0.;
        Some(FMeshBatchRasterPolicy {
            reverse: proxy.reverse_culling ^ negative,
            negative_determinant: negative,
            main_pass: proxy.render_in_main_pass,
            capture: proxy.render_in_main_pass && proxy.affect_dynamic_indirect_lighting,
            cast_shadow: proxy.cast_dynamic_shadow
                && self.card_segment_flags(instance, triangle).casts_shadow(),
            force_two_sided_shadow: proxy.cast_shadow_as_two_sided,
        })
    }

    /// Find the component-local instance before ray geometry is reordered by the BVH.
    pub fn card_instance(&self, triangle: usize) -> Option<usize> {
        let index = self
            .card_build
            .partition_point(|build| build.range.end <= triangle);
        self.card_build
            .get(index)
            .filter(|build| build.range.contains(&triangle))
            .map(|_| index)
    }

    /// Visit each source instance touched by the sorted triangle list exactly once.
    pub(super) fn visit_card_ranges(
        &self,
        indices: Option<&[usize]>,
        mut visit: impl FnMut(usize),
    ) {
        let mut remaining = indices;
        for (index, source) in self.card_build.iter().enumerate() {
            if let Some(faces) = remaining {
                let start = faces.partition_point(|&face| face < source.range.start);
                let tail = &faces[start..];
                if tail.is_empty() {
                    break;
                }
                if tail[0] >= source.range.end {
                    continue;
                }
                remaining = Some(&tail[tail.partition_point(|&face| face < source.range.end)..]);
            }
            if !source.range.is_empty() {
                visit(index);
            }
        }
    }

    /// Require both triangle endpoints to belong to the same undeformed source.
    pub(super) fn component_trace_bounds(
        &self,
        first: usize,
        last: usize,
    ) -> Option<(
        FPrimitiveSceneProxy,
        ue_core::box_sphere_bounds::FBoxSphereBounds,
    )> {
        let index = self.card_instance(first)?;
        let source = self.card_build.get(index)?;
        if source.proxy.instanced || !source.range.contains(&last) {
            return None;
        }
        let bounds = source
            .task
            .bounds
            .transform_by(source.transform)
            .scaled(source.proxy.bounds_scale);
        Some((source.proxy, bounds))
    }

    /// Build one visibility bound per component while retaining the original TLAS slot ranges.
    pub fn ray_tracing_component_bounds(
        &self,
    ) -> impl Iterator<
        Item = (
            std::ops::Range<usize>,
            ue_core::box_sphere_bounds::FBoxSphereBounds,
        ),
    > + '_ {
        use ue_core::box_sphere_bounds::FBoxSphereBoundsBuilder;
        self.mesh_card_components().map(|range| {
            let sources = &self.card_build[range.clone()];
            let first = &sources[0];
            let bounds = if first.proxy.instanced {
                let mut builder = FBoxSphereBoundsBuilder::default();
                for source in sources {
                    builder.append_transformed_box(source.task.bounds, source.transform);
                }
                builder.finish().unwrap_or_default()
            } else {
                first.task.bounds.transform_by(first.transform)
            };
            (range, bounds.scaled(first.proxy.bounds_scale))
        })
    }

    /// Keep source component spans intact after flattening sections into a shared draw.
    pub fn mesh_card_components(&self) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
        let mut offset = 0;
        self.card_build
            .split_inclusive(|source| source.component_end)
            .map(move |sources| {
                let first = offset;
                offset += sources.len();
                first..offset
            })
    }

    /// Expose the immutable rendering LOD only for rigid instances with a complete index stream.
    pub fn ray_tracing_instances(
        &self,
    ) -> Option<
        impl ExactSizeIterator<Item = (usize, &crate::mesh::FPositionVertexBuffer, FTransform)>,
    > {
        if self.has_component_motion() || self.card_build.is_empty() {
            return None;
        }
        let fallback = self.fallback.as_deref().filter(|_| !self.is_displaced());
        Some(
            self.card_build
                .iter()
                .enumerate()
                .map(move |(index, build)| {
                    if let Some(fb) = fallback {
                        (
                            fb.card_first_face(index),
                            build
                                .task
                                .fallback_ray_tracing
                                .as_ref()
                                .unwrap_or(&build.task.ray_tracing),
                            build.transform,
                        )
                    } else {
                        (build.range.start, &build.task.ray_tracing, build.transform)
                    }
                }),
        )
    }

    /// Visit component-specific tracing flags in the same order as the card build ranges.
    pub fn mesh_card_proxies(
        &self,
    ) -> impl ExactSizeIterator<Item = (FPrimitiveSceneProxy, bool)> + '_ {
        self.card_build
            .iter()
            .map(|build| (build.proxy, build.opaque_or_masked))
    }

    /// Expose source bounds without forcing distance field or card generation.
    pub fn mesh_card_bounds(
        &self,
    ) -> impl ExactSizeIterator<Item = (ue_core::box_sphere_bounds::FBoxSphereBounds, FTransform)> + '_
    {
        self.card_build
            .iter()
            .map(|build| (build.task.bounds, build.transform))
    }

    /// Identify the distance field object representation independently of material sharing.
    pub fn is_nanite_card_instance(&self, index: usize) -> bool {
        self.card_build.get(index).is_some_and(|build| {
            self.nanite_ranges
                .iter()
                .any(|range| range.start <= build.range.start && build.range.end <= range.end)
        })
    }

    /// Resolve the Nanite resource and ordered capture materials independently of draw batching.
    pub fn lumen_card_sharing_key(&self, index: usize) -> Option<(Arc<str>, Vec<String>)> {
        let source = self.card_build.get(index)?;
        let span = &source.range;
        if self.is_displaced()
            || !self
                .nanite_ranges
                .iter()
                .any(|range| range.start <= span.start && span.end <= range.end)
        {
            return None;
        }
        let mut bins = Vec::new();
        let mut add = |name: &Option<String>,
                       material: &Option<
            Result<crate::material_input::FMaterialResource, String>,
        >| {
            if let Some(value) = material {
                let resource = value.as_ref().ok()?;
                if resource.program.as_ref().is_some_and(|p| {
                    !p.compatible_with_lumen_card_sharing && p.uses_instance_card_data
                }) {
                    return None;
                }
            }
            bins.push(name.clone()?);
            Some(())
        };
        if self.sections().is_empty() {
            add(&self.material, &self.surface)?;
        } else {
            for section in self.sections() {
                let faces = section.triangles();
                let start = faces.partition_point(|i| *i < span.start);
                if faces.get(start).is_some_and(|i| *i < span.end) {
                    if section.dynamic_material.is_some() {
                        return None;
                    }
                    add(&section.material, &section.surface)?;
                }
            }
        }
        (!bins.is_empty()).then(|| (source.resource.clone(), bins))
    }

    /// Retrieve the asset volume independently of the current instance transform.
    pub fn distance_field_volume(
        &self,
        index: usize,
    ) -> Result<Option<&Arc<FDistanceFieldVolumeData>>, String> {
        let source = self.card_build.get(index).ok_or_else(|| {
            format!(
                "Unknown distance field instance {index} in {}",
                self.package
            )
        })?;
        source.task.distance_field().map_err(|e| {
            format!(
                "Resolve field for {} at {:?}: {e}",
                source.resource, source.range
            )
        })
    }

    /// Resolve the local record selected by the Lumen scene update.
    pub fn mesh_cards(
        &self,
        index: usize,
    ) -> Result<(&FCardRepresentationData, FTransform), String> {
        let build = self
            .card_build
            .get(index)
            .ok_or_else(|| format!("Unknown card source {index} for {}", self.package))?;
        build
            .task
            .resolve()
            .map(|asset| (asset, build.transform))
            .map_err(|e| {
                format!(
                    "Resolve cards for {} at {:?}: {e}",
                    self.package, build.range
                )
            })
    }
}
