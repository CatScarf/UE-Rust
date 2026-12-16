use crate::mesh::{FMeshDescription, FStaticMeshInstance, Triangle};
use crate::primitive_scene_proxy::FPrimitiveSceneProxy;
use mesh_utilities::{FClusteringParams, FDistanceFieldBuildSettings};
use render_assets::distance_field_volume_data::FDistanceFieldVolumeData;
use render_assets::mesh_card_representation::FCardRepresentationData;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use ue_core::transform::FTransform;

#[derive(Default)]
pub(crate) struct FCardRepresentationAsyncQueue {
    pending: BTreeMap<[u8; 32], Arc<FAsyncCardRepresentationTask>>,
    material_sides: std::collections::HashMap<String, (bool, bool)>,
    distance_field: Option<FDistanceFieldBuildSettings>,
}

struct FGenerateCardMeshContext {
    faces: Arc<[Triangle]>,
    flags: Arc<[bool]>,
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
    bounds: ue_core::box_sphere_bounds::FBoxSphereBounds,
    volume_source: Mutex<Option<FDistanceFieldSource>>,
    volume: OnceLock<Result<Option<Arc<FDistanceFieldVolumeData>>, String>>,
    source: Mutex<Option<FGenerateCardMeshContext>>,
    data: OnceLock<Result<FCardRepresentationData, String>>,
}

pub(crate) struct FMeshCardBuild {
    component_end: bool,
    proxy: FPrimitiveSceneProxy,
    opaque_or_masked: bool,
    task: Arc<FAsyncCardRepresentationTask>,
    resource: Arc<str>,
    pub range: std::ops::Range<usize>,
    pub local: FTransform,
    pub transform: FTransform,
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
        path: &str,
        range: std::ops::Range<usize>,
        poses: &[FTransform],
    ) -> Self {
        Self {
            proxy: component.into(),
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

    /// Use static mesh slot materials before any per-component overrides are applied.
    fn material_flags(
        &mut self,
        mesh: &FMeshDescription,
        slots: &[crate::static_material::FStaticMaterial],
        resolve: &dyn Fn(&str) -> Result<Option<std::path::PathBuf>, String>,
    ) -> Result<Vec<(bool, bool)>, String> {
        let mut groups = Vec::with_capacity(mesh.materials.len().max(1));
        for group in 0..mesh.materials.len().max(1) {
            let name = mesh.materials.get(group).map_or("", String::as_str);
            let material = crate::static_material::FStaticMaterial::resolve(slots, &[], name);
            let Some(path) = material else {
                groups.push((false, true));
                continue;
            };
            if let Some(&cached) = self.material_sides.get(path) {
                groups.push(cached);
                continue;
            }
            let sidedness =
                match resolve(path).map_err(|e| format!("Find mesh card material {path}: {e}"))? {
                    Some(file) => crate::material_input::FMaterialGraph::mesh_card_material_flags(
                        &file, path, resolve,
                    )
                    .map_err(|e| format!("Read mesh card group {group}: {e}"))?,
                    None => (false, true),
                };
            self.material_sides.insert(path.to_owned(), sidedness);
            groups.push(sidedness);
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

    /// Share the immutable source by path, build settings and effective material sidedness.
    fn task(
        &mut self,
        path: &str,
        mesh: &FMeshDescription,
        settings: &crate::engine_types::FMeshBuildSettings,
        material_flags: Vec<(bool, bool)>,
    ) -> Arc<FAsyncCardRepresentationTask> {
        let (flags, opaque): (Vec<_>, Vec<_>) = material_flags
            .into_iter()
            .map(|(two, solid)| {
                (
                    two || settings.generate_distance_field_as_if_two_sided,
                    solid,
                )
            })
            .unzip();
        let mut key = blake3::Hasher::new();
        let budget = settings.max_lumen_mesh_cards;
        let distance_field = self.distance_field.map(|base| FDistanceFieldBuildSettings {
            resolution_scale: settings.distance_field_resolution_scale,
            ..base
        });
        if let Some(field) = distance_field {
            key.update(&field.resolution_scale.to_le_bytes());
            key.update(&field.voxel_density.to_le_bytes());
            key.update(&field.max_per_mesh_resolution.to_le_bytes());
        }
        key.update(&budget.to_le_bytes());
        key.update(&flags.len().to_le_bytes());
        key.update(&(path.len() as u64).to_le_bytes());
        key.update(path.as_bytes());
        for channel in [&flags, &opaque] {
            for word in channel.chunks(64) {
                let bits = word
                    .iter()
                    .enumerate()
                    .fold(0u64, |bits, (i, &flag)| bits | (u64::from(flag) << i));
                key.update(&bits.to_le_bytes());
            }
        }
        let task = self
            .pending
            .entry(key.finalize().into())
            .or_insert_with(|| {
                let bounds =
                    ue_core::box_sphere_bounds::FBoxSphereBounds::from_points(&mesh.positions);
                let faces: Arc<[Triangle]> = mesh
                    .triangles
                    .iter()
                    .map(|face| face.map(|i| mesh.positions[i]))
                    .collect();
                let flags: Arc<[bool]> = flags.into();
                let volume_source =
                    distance_field
                        .filter(|s| s.resolution_scale > 0.)
                        .map(|settings| FDistanceFieldSource {
                            faces: Arc::clone(&faces),
                            flags: Arc::clone(&flags),
                            opaque,
                            settings,
                        });
                Arc::new(FAsyncCardRepresentationTask {
                    bounds,
                    volume_source: Mutex::new(volume_source),
                    volume: OnceLock::new(),
                    source: Mutex::new(Some(FGenerateCardMeshContext {
                        faces,
                        flags,
                        budget,
                        distance_field,
                    })),
                    data: OnceLock::new(),
                })
            });
        Arc::clone(task)
    }

    /// Resolve each source instance against its original triangle interval after material assignment.
    pub fn enqueue(
        &mut self,
        source: FCardSource,
        mesh: &FMeshDescription,
        instance: &mut FStaticMeshInstance,
        parent: FTransform,
        settings: &crate::engine_types::FMeshBuildSettings,
        materials: FCardSourceMaterials<'_>,
    ) -> Result<(), String> {
        let budget = settings.max_lumen_mesh_cards;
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
        let flags = self
            .material_flags(mesh, materials.slots, materials.resolve)
            .map_err(|e| format!("Build card sections for {}: {e}", source.path))?;
        let task = self.task(&source.path, mesh, settings, flags);
        let mut first = source.range.start;
        let mut poses = source.poses.into_iter().peekable();
        while let Some(pose) = poses.next() {
            let range = first..first + count;

            let opaque_or_masked = Self::is_opaque_or_masked(instance, &range);
            instance.card_build.push(FMeshCardBuild {
                component_end: poses.peek().is_none(),
                proxy: source.proxy,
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
                let bounds = [-1., 1.].map(|sign| {
                    std::array::from_fn(|i| {
                        (self.bounds.origin[i] + sign * self.bounds.box_extent[i]) as f32
                    })
                });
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
                    .build_with_distance_field(&faces, &flags, distance_field)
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
        if !source.range.contains(&last) {
            return None;
        }
        let bounds = source
            .task
            .bounds
            .transform_by(source.transform)
            .scaled(source.proxy.bounds_scale);
        Some((source.proxy, bounds))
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
