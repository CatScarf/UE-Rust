use crate::dataset::{FNiagaraDataBuffer, FNiagaraDataSet};
use crate::niagara_data_interface_rw::INDEX_NONE_U32;
use crate::niagara_gpu_instance_count_manager::FNiagaraGPUInstanceCountManager;
use std::sync::atomic::{AtomicI32, Ordering};

/// Snapshot of GPU particle data buffers submitted for async readback.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraGpuReadbackSource {
    pub count_offset: u32,
    pub float_data: Vec<f32>,
    pub int32_data: Vec<i32>,
    pub half_data: Vec<u16>,
    pub id_to_index_table: Vec<i32>,
    pub float_stride: usize,
    pub int32_stride: usize,
    pub half_stride: usize,
    pub num_float_components: usize,
    pub num_int32_components: usize,
    pub num_half_components: usize,
    pub num_instances_allocated: usize,
}

/// Async dataset readback coordinator matching UE `FNiagaraDataSetReadback`.
#[derive(Default)]
pub struct FNiagaraDataSetReadback {
    pending_readbacks: AtomicI32,
    source_name: String,
    data_set: FNiagaraDataSet,
    id_table: Vec<i32>,
    completed_count: u32,
}

impl FNiagaraDataSetReadback {
    /// Return true when no readbacks are in flight matching `IsReady`.
    pub fn is_ready(&self) -> bool {
        self.pending_readbacks.load(Ordering::Acquire) == 0
    }

    /// Return the source emitter name matching `GetSourceName`.
    pub fn get_source_name(&self) -> &str {
        &self.source_name
    }

    /// Borrow the read-back dataset once `is_ready()` is true matching `GetDataSet`.
    pub fn get_data_set(&self) -> Option<&FNiagaraDataSet> {
        self.is_ready().then_some(&self.data_set)
    }

    /// Borrow the read-back ID-to-index table.
    pub fn get_id_table(&self) -> &[i32] {
        &self.id_table
    }

    /// Return how many readbacks have completed on this handle.
    pub fn completed_count(&self) -> u32 {
        self.completed_count
    }

    /// Copy a CPU stateful emitter dataset directly matching the CPU branch of `EnqueueReadback`.
    pub fn enqueue_cpu_readback(
        &mut self,
        source_name: impl Into<String>,
        source_dataset: &FNiagaraDataSet,
    ) -> Result<(), String> {
        if !self.is_ready() {
            return Err("DataSetReadback already in flight".to_string());
        }
        self.source_name = source_name.into();
        let compiled = source_dataset.get_compiled_data().clone();
        self.data_set.init(Some(compiled), 2);
        self.id_table.clear();
        if let Some(src_buf) = source_dataset.get_current_data() {
            let count = src_buf.get_num_instances();
            let dst = self.data_set.begin_simulate(true)?;
            dst.allocate(count, false);
            src_buf.copy_to_unrelated(dst, 0, 0, count as i32);
            dst.set_num_instances(count);
            self.data_set.end_simulate(true)?;
        } else {
            let dst = self.data_set.begin_simulate(true)?;
            dst.allocate(0, false);
            dst.set_num_instances(0);
            self.data_set.end_simulate(true)?;
        }
        self.completed_count = self.completed_count.saturating_add(1);
        Ok(())
    }

    /// Enqueue and resolve a GPU dataset readback using `FNiagaraGPUInstanceCountManager` matching `GPUReadbackInternal`.
    pub fn enqueue_gpu_readback(
        &mut self,
        source_name: impl Into<String>,
        source_dataset: &FNiagaraDataSet,
        gpu_source: &FNiagaraGpuReadbackSource,
        count_manager: &FNiagaraGPUInstanceCountManager,
    ) -> Result<usize, String> {
        if !self.is_ready() {
            return Err("DataSetReadback already in flight".to_string());
        }
        self.source_name = source_name.into();
        let compiled = source_dataset.get_compiled_data().clone();
        self.data_set.init(Some(compiled), 2);
        self.pending_readbacks.fetch_add(1, Ordering::AcqRel);

        let instance_count = if gpu_source.count_offset == INDEX_NONE_U32 {
            0usize
        } else {
            let raw = count_manager.get_count(gpu_source.count_offset) as usize;
            raw.min(gpu_source.num_instances_allocated)
        };

        let dst = self.data_set.begin_simulate(true)?;
        dst.allocate(instance_count as u32, false);
        copy_planar_to_data_buffer(
            dst,
            instance_count,
            &gpu_source.float_data,
            &gpu_source.int32_data,
            &gpu_source.half_data,
            gpu_source.float_stride,
            gpu_source.int32_stride,
            gpu_source.half_stride,
            gpu_source.num_float_components,
            gpu_source.num_int32_components,
            gpu_source.num_half_components,
        );
        dst.set_num_instances(instance_count as u32);
        self.data_set.end_simulate(true)?;

        self.id_table.clear();
        if !gpu_source.id_to_index_table.is_empty() {
            self.id_table
                .extend_from_slice(&gpu_source.id_to_index_table);
        }

        self.pending_readbacks.fetch_sub(1, Ordering::AcqRel);
        self.completed_count = self.completed_count.saturating_add(1);
        Ok(instance_count)
    }
}

/// Async single-buffer readback matching UE `FNiagaraDataBufferReadback`.
#[derive(Debug, Default)]
pub struct FNiagaraDataBufferReadback {
    pending_readbacks: AtomicI32,
    pub readback_data_float: Vec<f32>,
    pub readback_data_int32: Vec<i32>,
    pub readback_data_half: Vec<u16>,
    pub readback_data_count: usize,
    pub readback_data_float_stride: usize,
    pub readback_data_int32_stride: usize,
    pub readback_data_half_stride: usize,
    pub readback_data_num_float_components: usize,
    pub readback_data_num_int32_components: usize,
    pub readback_data_num_half_components: usize,
}

impl FNiagaraDataBufferReadback {
    /// Return true when no readback operation is pending.
    pub fn is_ready(&self) -> bool {
        self.pending_readbacks.load(Ordering::Acquire) == 0
    }

    /// Gather GPU buffer components clamped to `num_instances_allocated` matching `GPUReadbackInternal` + `GatherResults`.
    pub fn enqueue_gpu_readback(
        &mut self,
        gpu_source: &FNiagaraGpuReadbackSource,
        count_manager: &FNiagaraGPUInstanceCountManager,
    ) -> usize {
        self.pending_readbacks.fetch_add(1, Ordering::AcqRel);
        let count = if gpu_source.count_offset == INDEX_NONE_U32 {
            0usize
        } else {
            let raw = count_manager.get_count(gpu_source.count_offset) as usize;
            raw.min(gpu_source.num_instances_allocated)
        };
        self.gather_results(
            count,
            &gpu_source.float_data,
            &gpu_source.int32_data,
            &gpu_source.half_data,
            gpu_source.float_stride,
            gpu_source.int32_stride,
            gpu_source.half_stride,
            gpu_source.num_float_components,
            gpu_source.num_int32_components,
            gpu_source.num_half_components,
        );
        self.pending_readbacks.fetch_sub(1, Ordering::AcqRel);
        count
    }

    /// Copy gathered planar component buffers into `dest_buffer` matching `ReadResultsToDataBuffer`.
    pub fn read_results_to_data_buffer(
        &self,
        dest_buffer: &mut FNiagaraDataBuffer,
    ) -> Result<(), String> {
        dest_buffer.allocate(self.readback_data_count as u32, false);
        copy_planar_to_data_buffer(
            dest_buffer,
            self.readback_data_count,
            &self.readback_data_float,
            &self.readback_data_int32,
            &self.readback_data_half,
            self.readback_data_float_stride,
            self.readback_data_int32_stride,
            self.readback_data_half_stride,
            self.readback_data_num_float_components,
            self.readback_data_num_int32_components,
            self.readback_data_num_half_components,
        );
        dest_buffer.set_num_instances(self.readback_data_count as u32);
        Ok(())
    }

    /// Copy raw component slices into staging vectors matching `GatherResults`.
    #[allow(clippy::too_many_arguments)]
    fn gather_results(
        &mut self,
        instance_count: usize,
        float_data: &[f32],
        int32_data: &[i32],
        half_data: &[u16],
        float_stride: usize,
        int32_stride: usize,
        half_stride: usize,
        num_float_components: usize,
        num_int32_components: usize,
        num_half_components: usize,
    ) {
        self.readback_data_float.clear();
        self.readback_data_float.extend_from_slice(
            &float_data[..float_data.len().min(num_float_components * float_stride)],
        );
        self.readback_data_int32.clear();
        self.readback_data_int32.extend_from_slice(
            &int32_data[..int32_data.len().min(num_int32_components * int32_stride)],
        );
        self.readback_data_half.clear();
        self.readback_data_half.extend_from_slice(
            &half_data[..half_data.len().min(num_half_components * half_stride)],
        );
        self.readback_data_count = instance_count;
        self.readback_data_float_stride = float_stride;
        self.readback_data_int32_stride = int32_stride;
        self.readback_data_half_stride = half_stride;
        self.readback_data_num_float_components = num_float_components;
        self.readback_data_num_int32_components = num_int32_components;
        self.readback_data_num_half_components = num_half_components;
    }
}

/// Copy planar float/int32/half slices into a `FNiagaraDataBuffer`.
#[allow(clippy::too_many_arguments)]
fn copy_planar_to_data_buffer(
    dst: &mut FNiagaraDataBuffer,
    instance_count: usize,
    float_data: &[f32],
    int32_data: &[i32],
    half_data: &[u16],
    float_stride: usize,
    int32_stride: usize,
    half_stride: usize,
    num_float_components: usize,
    num_int32_components: usize,
    num_half_components: usize,
) {
    for c in 0..num_float_components {
        let base = c * float_stride;
        if let Some(comp) = dst.get_float_component_mut(c) {
            for i in 0..instance_count {
                if let (Some(&val), Some(slot)) = (float_data.get(base + i), comp.get_mut(i)) {
                    *slot = val.to_bits();
                }
            }
        }
    }
    for c in 0..num_int32_components {
        let base = c * int32_stride;
        if let Some(comp) = dst.get_int32_component_mut(c) {
            for i in 0..instance_count {
                if let (Some(&val), Some(slot)) = (int32_data.get(base + i), comp.get_mut(i)) {
                    *slot = val as u32;
                }
            }
        }
    }
    for c in 0..num_half_components {
        let base = c * half_stride;
        if let Some(comp) = dst.get_half_component_mut(c) {
            for i in 0..instance_count {
                if let (Some(&val), Some(slot)) = (half_data.get(base + i), comp.get_mut(i)) {
                    *slot = u32::from(val);
                }
            }
        }
    }
}
