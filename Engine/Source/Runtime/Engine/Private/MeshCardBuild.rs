use crate::mesh::{FMeshDescription, FStaticMeshInstance, Triangle};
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
    source: Mutex<Option<FGenerateCardMeshContext>>,
    data: OnceLock<Result<FCardRepresentationData, String>>,
}

pub(crate) struct FMeshCardBuild {
    task: Arc<FAsyncCardRepresentationTask>,
    pub transform: FTransform,
}

impl FCardRepresentationAsyncQueue {
    /// Share derived data only when both local triangles and section sidedness match.
    pub fn enqueue(
        &mut self,
        mesh: &FMeshDescription,
        instance: &FStaticMeshInstance,
        transform: FTransform,
        settings: &crate::engine_types::FMeshBuildSettings,
    ) -> Option<FMeshCardBuild> {
        let budget = settings.max_lumen_mesh_cards;
        if mesh.triangles.is_empty() || budget == 0 {
            return None;
        }
        let mut two_sided =
            vec![settings.generate_distance_field_as_if_two_sided; mesh.triangles.len()];
        for section in instance.sections() {
            if section
                .surface
                .as_ref()
                .and_then(|value| value.as_ref().ok())
                .is_some_and(|m| m.two_sided)
            {
                for &index in section.triangles() {
                    two_sided[index] = true;
                }
            }
        }
        let mut key = blake3::Hasher::new();
        key.update(&budget.to_le_bytes());
        key.update(&(mesh.positions.len() as u64).to_le_bytes());
        for point in &mesh.positions {
            for value in point {
                key.update(&value.to_bits().to_le_bytes());
            }
        }
        for (face, flag) in mesh.triangles.iter().zip(&two_sided) {
            for index in face {
                key.update(&index.to_le_bytes());
            }
            key.update(&[u8::from(*flag)]);
        }
        let task = self
            .pending
            .entry(key.finalize().into())
            .or_insert_with(|| {
                let source = mesh
                    .triangles
                    .iter()
                    .map(|face| face.map(|i| mesh.positions[i]))
                    .collect();
                Arc::new(FAsyncCardRepresentationTask {
                    source: Mutex::new(Some(FGenerateCardMeshContext {
                        faces: source,
                        flags: two_sided,
                        budget,
                    })),
                    data: OnceLock::new(),
                })
            });
        Some(FMeshCardBuild {
            task: Arc::clone(task),
            transform,
        })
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
    pub fn prepare_mesh_cards<'a>(meshes: impl Iterator<Item = &'a Self>) -> Result<(), String> {
        let mut seen = std::collections::BTreeSet::new();
        let mut pending = Vec::new();
        for mesh in meshes {
            if let Some(build) = &mesh.card_build
                && build.task.data.get().is_none()
                && seen.insert(Arc::as_ptr(&build.task))
            {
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

    /// Expose local-space derived data separately from the current instance transform.
    pub fn mesh_cards(&self) -> Result<Option<(&FCardRepresentationData, FTransform)>, String> {
        let Some(build) = &self.card_build else {
            return Ok(None);
        };
        let asset = build
            .task
            .resolve()
            .map_err(|e| format!("Resolve cards for {}: {e}", self.package))?;
        Ok(Some((asset, build.transform)))
    }
}
