use hashbrown::HashMap;
use std::sync::Arc;

/// Persistent static-mesh handle matching `FNiagaraSharedDataID_StaticMesh`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSharedDataIDStaticMesh {
    pub index: i32,
    pub acquire_tag: i32,
}

/// 16-byte GPU record matching `FNiagaraSharedDataGPU_StaticMesh` (`static_assert(sizeof == 16)`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct FNiagaraSharedDataGPUStaticMesh {
    pub id_tag: i32,
    pub distance_field_index: i32,
    pub primitive_index: i32,
    pub reserved: i32,
}

/// Shared CPU tracking record matching `FNiagaraSharedData_StaticMesh`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSharedDataStaticMesh {
    pub id: FNiagaraSharedDataIDStaticMesh,
    pub primitive_id: u32,
    pub component_id: u64,
    pub invalidated: bool,
}

/// Primitive scene lookup entry supplied to `FNiagaraDataManagerStaticMeshRTProxy::pre_tick`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FStaticMeshPrimitiveSceneEntry {
    pub distance_field_index: Option<i32>,
    pub primitive_index: i32,
}

/// Render-thread GPU structured buffer proxy matching `FNiagaraDataManager_StaticMesh_RTProxy`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataManagerStaticMeshRTProxy {
    pub primitive_to_mesh_id: HashMap<u32, FNiagaraSharedDataIDStaticMesh>,
    pub num_slots: usize,
    pub gpu_buffer: Option<Vec<FNiagaraSharedDataGPUStaticMesh>>,
}

impl FNiagaraDataManagerStaticMeshRTProxy {
    /// Register a primitive-to-mesh-ID mapping (`Add`).
    pub fn add(&mut self, primitive_id: u32, mesh_id: FNiagaraSharedDataIDStaticMesh) {
        self.primitive_to_mesh_id.insert(primitive_id, mesh_id);
    }

    /// Remove a primitive mapping (`Remove`).
    pub fn remove(&mut self, primitive_id: u32) {
        self.primitive_to_mesh_id.remove(&primitive_id);
    }

    /// Update slot buffer capacity (`SetNumSlots`).
    pub fn set_num_slots(&mut self, num_slots: usize) {
        self.num_slots = num_slots;
    }

    /// Build the per-frame GPU structured buffer (min 1 element) matching `PreTick`.
    pub fn pre_tick<F>(&mut self, mut lookup_scene: F)
    where
        F: FnMut(u32) -> Option<FStaticMeshPrimitiveSceneEntry>,
    {
        if self.gpu_buffer.is_some() {
            return;
        }
        let mut buffer = vec![FNiagaraSharedDataGPUStaticMesh::default(); self.num_slots];
        for (&prim_id, &mesh_id) in &self.primitive_to_mesh_id {
            if let Some(scene_info) = lookup_scene(prim_id)
                && mesh_id.index >= 0
                && (mesh_id.index as usize) < buffer.len()
            {
                let slot = &mut buffer[mesh_id.index as usize];
                slot.id_tag = mesh_id.acquire_tag;
                slot.distance_field_index = scene_info.distance_field_index.unwrap_or(-1);
                slot.primitive_index = scene_info.primitive_index;
            }
        }
        if buffer.is_empty() {
            buffer.push(FNiagaraSharedDataGPUStaticMesh::default());
        }
        self.gpu_buffer = Some(buffer);
    }

    /// Release the transient frame GPU buffer matching `EndFrame`.
    pub fn end_frame(&mut self) {
        self.gpu_buffer = None;
    }
}

/// Game-thread static mesh indirect data manager matching UE `UNiagaraDataManager_StaticMesh`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataManagerStaticMesh {
    pub id_acquire_tag: i32,
    pub num_slots: usize,
    pub free_slots: Vec<i32>,
    pub tracked_components: HashMap<u64, Arc<FNiagaraSharedDataStaticMesh>>,
    pub rt_proxy: FNiagaraDataManagerStaticMeshRTProxy,
}

impl UNiagaraDataManagerStaticMesh {
    /// Return existing handle or allocate a new slot (reusing `free_slots`) matching `GetOrCreateSharedMeshData`.
    pub fn get_or_create_shared_mesh_data(
        &mut self,
        component_id: u64,
        primitive_id: u32,
    ) -> Arc<FNiagaraSharedDataStaticMesh> {
        if let Some(existing) = self.tracked_components.get(&component_id) {
            return Arc::clone(existing);
        }
        let id_index = self.free_slots.pop().unwrap_or(self.num_slots as i32);
        self.num_slots = self.num_slots.max((id_index + 1) as usize);
        let id = FNiagaraSharedDataIDStaticMesh {
            index: id_index,
            acquire_tag: self.id_acquire_tag,
        };
        let shared = Arc::new(FNiagaraSharedDataStaticMesh {
            id,
            primitive_id,
            component_id,
            invalidated: false,
        });
        self.tracked_components
            .insert(component_id, Arc::clone(&shared));
        self.rt_proxy.add(primitive_id, id);
        self.rt_proxy.set_num_slots(self.num_slots);
        shared
    }

    /// Advance acquire tag, prune unreferenced or dead components, and compact `num_slots` (`EndFrame`).
    pub fn end_frame<F>(&mut self, mut is_component_valid: F) -> Vec<u32>
    where
        F: FnMut(u64) -> bool,
    {
        self.id_acquire_tag += 1;
        let mut to_remove = Vec::new();
        let mut max_slot: i32 = -1;

        let keys: Vec<u64> = self.tracked_components.keys().copied().collect();
        for comp_id in keys {
            let keep = if let Some(entry) = self.tracked_components.get(&comp_id) {
                is_component_valid(comp_id) && Arc::strong_count(entry) > 1
            } else {
                false
            };
            if keep {
                if let Some(entry) = self.tracked_components.get(&comp_id) {
                    max_slot = max_slot.max(entry.id.index);
                }
            } else if let Some(mut entry) = self.tracked_components.remove(&comp_id) {
                if let Some(inner) = Arc::get_mut(&mut entry) {
                    inner.invalidated = true;
                }
                to_remove.push(entry.primitive_id);
                self.free_slots.push(entry.id.index);
            }
        }

        self.num_slots = (max_slot + 1).max(0) as usize;
        if !to_remove.is_empty() {
            for &prim_id in &to_remove {
                self.rt_proxy.remove(prim_id);
            }
            self.rt_proxy.set_num_slots(self.num_slots);
        }
        to_remove
    }
}
