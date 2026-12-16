use std::sync::Arc;

use crate::niagara_sim_cache::{
    FNiagaraSimCacheDataBuffers, FNiagaraSimCacheDataBuffersLayout, FSimCacheTransform,
    UNiagaraSimCache,
};

/// Data interface reading particle frames from a `UNiagaraSimCache`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterfaceSimCacheReader {
    pub sim_cache: Option<Arc<UNiagaraSimCache>>,
    pub emitter_binding: String,
}

/// Per-instance runtime handle bound to a `UNiagaraSimCache` and resolved emitter index.
#[derive(Clone, Debug, Default)]
pub struct FNDISimCacheReaderInstanceData {
    pub sim_cache: Option<Arc<UNiagaraSimCache>>,
    pub emitter_index: i32,
    pub target_local_to_world: FSimCacheTransform,
}

impl UNiagaraDataInterfaceSimCacheReader {
    /// Initialize per-instance reader data by resolving `emitter_binding` inside `sim_cache`.
    pub fn init_per_instance_data(
        &self,
        target_local_to_world: FSimCacheTransform,
    ) -> FNDISimCacheReaderInstanceData {
        let emitter_index = self.resolve_emitter_index();
        FNDISimCacheReaderInstanceData {
            sim_cache: self.sim_cache.clone(),
            emitter_index,
            target_local_to_world,
        }
    }

    /// Resolve `emitter_binding` against the cache's emitter layouts (`-1` when system or missing).
    pub fn resolve_emitter_index(&self) -> i32 {
        let Some(cache) = self.sim_cache.as_ref() else {
            return -1;
        };
        if self.emitter_binding.is_empty() {
            return -1;
        }
        cache
            .emitter_layouts
            .iter()
            .position(|l| l.layout_name == self.emitter_binding)
            .map_or(-1, |idx| idx as i32)
    }
}

impl FNDISimCacheReaderInstanceData {
    /// Return the number of frames stored in the bound simulation cache.
    pub fn get_num_frames(&self) -> i32 {
        self.sim_cache
            .as_ref()
            .map_or(0, |c| c.get_num_frames() as i32)
    }

    /// Return the number of emitters stored in the bound simulation cache.
    pub fn get_num_emitters(&self) -> i32 {
        self.sim_cache
            .as_ref()
            .map_or(0, |c| c.get_num_emitters() as i32)
    }

    /// Return the resolved emitter index (`-1` for system data or invalid binding).
    pub fn get_emitter_index(&self) -> i32 {
        self.emitter_index
    }

    /// Resolve the layout and frame data buffers for `frame_index`.
    fn frame_buffers(
        &self,
        frame_index: i32,
    ) -> Option<(
        &FNiagaraSimCacheDataBuffersLayout,
        &FNiagaraSimCacheDataBuffers,
        &FSimCacheTransform,
    )> {
        let cache = self.sim_cache.as_ref()?;
        if frame_index < 0 {
            return None;
        }
        let frame = cache.cache_frames.get(frame_index as usize)?;
        if self.emitter_index < 0 {
            return Some((
                &cache.system_layout,
                &frame.system_data.system_data_buffers,
                &frame.local_to_world,
            ));
        }
        let idx = self.emitter_index as usize;
        let layout = cache.emitter_layouts.get(idx)?;
        let em_frame = frame.emitter_data.get(idx)?;
        Some((
            layout,
            &em_frame.particle_data_buffers,
            &frame.local_to_world,
        ))
    }

    /// Return the number of cached particle instances at `frame_index`.
    pub fn get_num_instances(&self, frame_index: i32) -> i32 {
        self.frame_buffers(frame_index)
            .map_or(0, |(_, bufs, _)| bufs.num_instances as i32)
    }

    /// Read an `int32` attribute for `(frame_index, instance_index)`.
    pub fn get_instance_int(
        &self,
        frame_index: i32,
        instance_index: i32,
        attribute: &str,
    ) -> Option<i32> {
        let (layout, bufs, _) = self.frame_buffers(frame_index)?;
        if instance_index < 0 || (instance_index as u32) >= bufs.num_instances {
            return None;
        }
        let var = layout.find_variable(attribute)?;
        if var.int32_count == 0 {
            return None;
        }
        let n = bufs.num_instances as usize;
        let idx = (var.int32_offset as usize) * n + (instance_index as usize);
        bufs.int32_data.get(idx).map(|&bits| bits as i32)
    }

    /// Read a scalar `float` attribute for `(frame_index, instance_index)`.
    pub fn get_instance_float(
        &self,
        frame_index: i32,
        instance_index: i32,
        attribute: &str,
    ) -> Option<f32> {
        let (layout, bufs, _) = self.frame_buffers(frame_index)?;
        if instance_index < 0 || (instance_index as u32) >= bufs.num_instances {
            return None;
        }
        let var = layout.find_variable(attribute)?;
        if var.float_count == 0 {
            return None;
        }
        bufs.read_float(var.float_offset as usize, instance_index as usize)
    }

    /// Read a `Vector2` attribute for `(frame_index, instance_index)`.
    pub fn get_instance_vec2(
        &self,
        frame_index: i32,
        instance_index: i32,
        attribute: &str,
    ) -> Option<[f32; 2]> {
        let (layout, bufs, _) = self.frame_buffers(frame_index)?;
        if instance_index < 0 || (instance_index as u32) >= bufs.num_instances {
            return None;
        }
        let var = layout.find_variable(attribute)?;
        if var.float_count < 2 {
            return None;
        }
        let base = var.float_offset as usize;
        let i = instance_index as usize;
        Some([bufs.read_float(base, i)?, bufs.read_float(base + 1, i)?])
    }

    /// Read a `Vector3` attribute for `(frame_index, instance_index)`.
    pub fn get_instance_vec3(
        &self,
        frame_index: i32,
        instance_index: i32,
        attribute: &str,
    ) -> Option<[f32; 3]> {
        let (layout, bufs, _) = self.frame_buffers(frame_index)?;
        if instance_index < 0 || (instance_index as u32) >= bufs.num_instances {
            return None;
        }
        let var = layout.find_variable(attribute)?;
        if var.float_count < 3 {
            return None;
        }
        let base = var.float_offset as usize;
        let i = instance_index as usize;
        Some([
            bufs.read_float(base, i)?,
            bufs.read_float(base + 1, i)?,
            bufs.read_float(base + 2, i)?,
        ])
    }

    /// Read a `Vector4` or `LinearColor` attribute for `(frame_index, instance_index)`.
    pub fn get_instance_vec4(
        &self,
        frame_index: i32,
        instance_index: i32,
        attribute: &str,
    ) -> Option<[f32; 4]> {
        let (layout, bufs, _) = self.frame_buffers(frame_index)?;
        if instance_index < 0 || (instance_index as u32) >= bufs.num_instances {
            return None;
        }
        let var = layout.find_variable(attribute)?;
        if var.float_count < 4 {
            return None;
        }
        let base = var.float_offset as usize;
        let i = instance_index as usize;
        Some([
            bufs.read_float(base, i)?,
            bufs.read_float(base + 1, i)?,
            bufs.read_float(base + 2, i)?,
            bufs.read_float(base + 3, i)?,
        ])
    }

    /// Read a cached position attribute with optional transform rebasing to target world space.
    pub fn get_instance_position(
        &self,
        frame_index: i32,
        instance_index: i32,
        attribute: &str,
        b_rebase: bool,
    ) -> Option<[f32; 3]> {
        let (layout, _, frame_xform) = self.frame_buffers(frame_index)?;
        let pos = self.get_instance_vec3(frame_index, instance_index, attribute)?;
        if !b_rebase || layout.b_local_space {
            return Some(pos);
        }
        let delta = [
            self.target_local_to_world.translation[0] - frame_xform.translation[0],
            self.target_local_to_world.translation[1] - frame_xform.translation[1],
            self.target_local_to_world.translation[2] - frame_xform.translation[2],
        ];
        Some([pos[0] + delta[0], pos[1] + delta[1], pos[2] + delta[2]])
    }

    /// Look up the particle buffer index corresponding to a persistent `FNiagaraID.index`.
    pub fn get_instance_index_from_id(&self, frame_index: i32, particle_id_index: i32) -> i32 {
        let Some((_, bufs, _)) = self.frame_buffers(frame_index) else {
            return -1;
        };
        if particle_id_index < 0 {
            return -1;
        }
        bufs.id_to_index_table
            .get(particle_id_index as usize)
            .copied()
            .unwrap_or(-1)
    }
}
