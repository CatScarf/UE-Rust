use crate::mesh::{FMeshDescription, FStaticMeshInstance, Triangle};
use crate::primitive_scene_proxy::FPrimitiveSceneProxy;
use mesh_utilities::FClusteringParams;
use render_assets::mesh_card_representation::FCardRepresentationData;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use ue_core::transform::FTransform;

#[derive(Default)]
pub(crate) struct FCardRepresentationAsyncQueue {
    pending: BTreeMap<[u8; 32], Arc<FAsyncCardRepresentationTask>>,
}

struct FGenerateCardMeshContext {
    faces: Vec<Triangle>,
    flags: Vec<bool>,
    budget: usize,
}

pub(crate) struct FAsyncCardRepresentationTask {
    bounds: ue_core::box_sphere_bounds::FBoxSphereBounds,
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
    /// Preserve per-material two-sidedness without merging unrelated child assets into a single budget.
    fn material_flags(
        instance: &FStaticMeshInstance,
        range: &std::ops::Range<usize>,
        force: bool,
    ) -> Vec<bool> {
        let mut flags = vec![force; range.len()];
        if !force {
            for section in instance.sections() {
                if !section
                    .surface
                    .as_ref()
                    .and_then(|v| v.as_ref().ok())
                    .is_some_and(|m| m.two_sided)
                {
                    continue;
                }
                let indices = section.triangles();
                let begin = indices.partition_point(|i| *i < range.start);
                for &i in indices[begin..].iter().take_while(|i| **i < range.end) {
                    flags[i - range.start] = true;
                }
            }
        }
        flags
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
        budget: usize,
        flags: Vec<bool>,
    ) -> Arc<FAsyncCardRepresentationTask> {
        let mut key = blake3::Hasher::new();
        key.update(&budget.to_le_bytes());
        key.update(&flags.len().to_le_bytes());
        key.update(&(path.len() as u64).to_le_bytes());
        key.update(path.as_bytes());
        for word in flags.chunks(64) {
            let bits = word
                .iter()
                .enumerate()
                .fold(0u64, |bits, (i, &flag)| bits | (u64::from(flag) << i));
            key.update(&bits.to_le_bytes());
        }
        let task = self
            .pending
            .entry(key.finalize().into())
            .or_insert_with(|| {
                let bounds =
                    ue_core::box_sphere_bounds::FBoxSphereBounds::from_points(&mesh.positions);
                let faces = mesh
                    .triangles
                    .iter()
                    .map(|face| face.map(|i| mesh.positions[i]))
                    .collect();
                Arc::new(FAsyncCardRepresentationTask {
                    bounds,
                    source: Mutex::new(Some(FGenerateCardMeshContext {
                        faces,
                        flags,
                        budget,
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
    ) -> Result<(), String> {
        let budget = settings.max_lumen_mesh_cards;
        let count = mesh.triangles.len();
        if count == 0 || budget == 0 {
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
        let mut first = source.range.start;
        let mut poses = source.poses.into_iter().peekable();
        while let Some(pose) = poses.next() {
            let range = first..first + count;
            let flags = Self::material_flags(
                instance,
                &range,
                settings.generate_distance_field_as_if_two_sided,
            );
            let task = self.task(&source.path, mesh, budget, flags);
            let opaque_or_masked = Self::is_opaque_or_masked(instance, &range);
            instance.card_build.push(FMeshCardBuild {
                component_end: poses.peek().is_none(),
                proxy: source.proxy,
                resource: resource.clone(),
                opaque_or_masked,
                task,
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
    /// Resolve a source once even when multiple material sections request it concurrently.
    fn resolve(&self) -> Result<&FCardRepresentationData, String> {
        self.data
            .get_or_init(|| {
                let FGenerateCardMeshContext {
                    faces,
                    flags,
                    budget,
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
                    .build_mesh_cards(&faces, &flags)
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
