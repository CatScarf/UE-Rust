use std::sync::Arc;

use hashbrown::HashMap;
use parking_lot::Mutex;

use crate::compiled_data::FNiagaraDataSetCompiledData;
use crate::dataset::{FNiagaraDataBuffer, FNiagaraDataSet};
use crate::niagara_data_interface_rw::INDEX_NONE_U32;
use crate::niagara_gpu_instance_count_manager::FNiagaraGPUInstanceCountManager;
use crate::niagara_stateless_emitter_instance::FNiagaraStatelessEmitterInstance;

/// Canonical GPU compute data manager name (`FNiagaraStatelessComputeManager::GetManagerName`).
pub const STATELESS_COMPUTE_MANAGER_NAME: &str = "FNiagaraStatelessComputeManager";

/// Cached per-emitter dataset slot recycled across frames (`FStatelessDataCache`).
pub struct FStatelessDataCache {
    pub data_set_layout_hash: u32,
    pub compiled_data: Arc<FNiagaraDataSetCompiledData>,
    pub data_set: FNiagaraDataSet,
    pub gpu_count_offset: u32,
}

impl FStatelessDataCache {
    /// Construct a new cache entry initialized with `compiled_data`.
    pub fn new(layout_hash: u32, compiled_data: Arc<FNiagaraDataSetCompiledData>) -> Self {
        let mut data_set = FNiagaraDataSet::new();
        data_set.init(Some(Arc::clone(&compiled_data)), 1);
        Self {
            data_set_layout_hash: layout_hash,
            compiled_data,
            data_set,
            gpu_count_offset: INDEX_NONE_U32,
        }
    }
}

/// Deferred stateless particle generation request queued between `PreInitViews` and `PreRender`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FStatelessDataGenerationRequest {
    pub emitter_key: u64,
    pub active_particles: u32,
}

/// Render-thread buffer pool and deferred generator for stateless Niagara emitters.
pub struct FNiagaraStatelessComputeManager {
    used_data: HashMap<u64, FStatelessDataCache>,
    free_data: Vec<FStatelessDataCache>,
    counts_to_release: Vec<u32>,
    b_allow_deferred_generation: bool,
    gpu_generation_requests: Vec<FStatelessDataGenerationRequest>,
    guard: Mutex<()>,
}

impl Default for FNiagaraStatelessComputeManager {
    /// Construct an empty stateless compute manager.
    fn default() -> Self {
        Self {
            used_data: HashMap::new(),
            free_data: Vec::new(),
            counts_to_release: Vec::new(),
            b_allow_deferred_generation: false,
            gpu_generation_requests: Vec::new(),
            guard: Mutex::new(()),
        }
    }
}

impl FNiagaraStatelessComputeManager {
    /// Enable deferred generation during the view-init to pre-render window.
    pub fn on_pre_init_views(&mut self) {
        self.b_allow_deferred_generation = true;
    }

    /// Acquire or reuse a frame data buffer for `emitter_key` and populate active particle counts.
    pub fn get_data_buffer(
        &mut self,
        emitter_key: u64,
        layout_hash: u32,
        compiled_data: &Arc<FNiagaraDataSetCompiledData>,
        emitter_instance: &FNiagaraStatelessEmitterInstance,
        count_manager: &mut FNiagaraGPUInstanceCountManager,
    ) -> Option<&FNiagaraDataBuffer> {
        let _lock = self.guard.lock();
        if !self.used_data.contains_key(&emitter_key) {
            let active_particles = emitter_instance.get_num_particles();
            if active_particles == 0 {
                return None;
            }
            let mut cache = if let Some(pos) = self
                .free_data
                .iter()
                .position(|c| c.data_set_layout_hash == layout_hash)
            {
                self.free_data.swap_remove(pos)
            } else {
                FStatelessDataCache::new(layout_hash, Arc::clone(compiled_data))
            };

            let offset = count_manager.acquire_entry();
            cache.gpu_count_offset = offset;
            count_manager.add_instance_count_init_task(offset, active_particles);

            if let Ok(dst) = cache.data_set.begin_simulate(true) {
                dst.allocate(active_particles, false);
                dst.set_num_instances(active_particles);
                let _ = cache.data_set.end_simulate(true);
            }

            if self.b_allow_deferred_generation {
                self.gpu_generation_requests
                    .push(FStatelessDataGenerationRequest {
                        emitter_key,
                        active_particles,
                    });
            }
            self.used_data.insert(emitter_key, cache);
        }
        self.used_data
            .get(&emitter_key)
            .and_then(|c| c.data_set.get_current_data())
    }

    /// Flush all deferred stateless generation requests at `PreRender`, returning request count.
    pub fn on_pre_render(&mut self, count_manager: &mut FNiagaraGPUInstanceCountManager) -> usize {
        self.b_allow_deferred_generation = false;
        count_manager.process_init_instance_count_tasks();
        let count = self.gpu_generation_requests.len();
        self.gpu_generation_requests.clear();
        count
    }

    /// Recycle all frame-used stateless caches into the free pool and release GPU count entries.
    pub fn on_post_post_render(&mut self, count_manager: &mut FNiagaraGPUInstanceCountManager) {
        self.b_allow_deferred_generation = false;
        self.gpu_generation_requests.clear();
        for (_, mut cache) in self.used_data.drain() {
            if cache.gpu_count_offset != INDEX_NONE_U32 {
                self.counts_to_release.push(cache.gpu_count_offset);
                cache.gpu_count_offset = INDEX_NONE_U32;
            }
            self.free_data.push(cache);
        }
        if !self.counts_to_release.is_empty() {
            count_manager.free_entry_array(&self.counts_to_release);
            self.counts_to_release.clear();
        }
    }

    /// Return `(used_cache_count, free_cache_count)` for pool inspection.
    pub fn cache_counts(&self) -> (usize, usize) {
        (self.used_data.len(), self.free_data.len())
    }
}
