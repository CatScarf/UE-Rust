use crate::compiled_data::{ENiagaraSimTarget, FNiagaraDataSetCompiledData};
use std::sync::Arc;

/// Round a byte size up to the 16-byte vector boundary plus one vector of slack.
fn safe_component_stride(required_bytes: u32) -> u32 {
    ((required_bytes + 15) & !15) + 16
}

/// One CPU-side frame of Niagara particle data.
pub struct FNiagaraDataBuffer {
    pub(crate) compiled_data: Arc<FNiagaraDataSetCompiledData>,
    pub(crate) num_instances: u32,
    pub(crate) num_instances_allocated: u32,
    pub(crate) float_stride: u32,
    pub(crate) int32_stride: u32,
    pub(crate) half_stride: u32,
    pub(crate) float_data: Vec<Vec<u32>>,
    pub(crate) int32_data: Vec<Vec<u32>>,
    pub(crate) half_data: Vec<Vec<u32>>,
    pub(crate) id_to_index_table: Vec<i32>,
    pub(crate) num_spawned_instances: u32,
    pub(crate) id_acquire_tag: i32,
}

impl FNiagaraDataBuffer {
    /// Create an empty data buffer bound to a compiled layout.
    pub fn new(compiled_data: Arc<FNiagaraDataSetCompiledData>) -> Self {
        Self {
            compiled_data,
            num_instances: 0,
            num_instances_allocated: 0,
            float_stride: 0,
            int32_stride: 0,
            half_stride: 0,
            float_data: Vec::new(),
            int32_data: Vec::new(),
            half_data: Vec::new(),
            id_to_index_table: Vec::new(),
            num_spawned_instances: 0,
            id_acquire_tag: 0,
        }
    }

    /// Return the number of valid instances in this buffer.
    pub fn get_num_instances(&self) -> u32 {
        self.num_instances
    }

    /// Set the number of valid instances in this buffer.
    pub fn set_num_instances(&mut self, num_instances: u32) {
        self.num_instances = num_instances;
    }

    /// Return the number of allocated instances.
    pub fn get_num_instances_allocated(&self) -> u32 {
        self.num_instances_allocated
    }

    /// Return the byte stride between float component buffers.
    pub fn get_float_stride(&self) -> u32 {
        self.float_stride
    }

    /// Return the byte stride between int32 component buffers.
    pub fn get_int32_stride(&self) -> u32 {
        self.int32_stride
    }

    /// Return the byte stride between half component buffers.
    pub fn get_half_stride(&self) -> u32 {
        self.half_stride
    }

    /// Return the persistent ID-to-index table.
    pub fn get_id_table(&self) -> &[i32] {
        &self.id_to_index_table
    }

    /// Return the persistent ID-to-index table mutably.
    pub fn get_id_table_mut(&mut self) -> &mut Vec<i32> {
        &mut self.id_to_index_table
    }

    /// Return the ID acquisition tag stored with this frame.
    pub fn get_id_acquire_tag(&self) -> i32 {
        self.id_acquire_tag
    }

    /// Set the ID acquisition tag stored with this frame.
    pub fn set_id_acquire_tag(&mut self, id_acquire_tag: i32) {
        self.id_acquire_tag = id_acquire_tag;
    }

    /// Return the number of spawned instances in this frame.
    pub fn get_num_spawned_instances(&self) -> u32 {
        self.num_spawned_instances
    }

    /// Set the number of spawned instances in this frame.
    pub fn set_num_spawned_instances(&mut self, num_spawned_instances: u32) {
        self.num_spawned_instances = num_spawned_instances;
    }

    /// Return one float component's raw words.
    pub fn get_float_component(&self, component_index: usize) -> Option<&[u32]> {
        self.float_data.get(component_index).map(Vec::as_slice)
    }

    /// Return one float component's raw words mutably.
    pub fn get_float_component_mut(&mut self, component_index: usize) -> Option<&mut Vec<u32>> {
        self.float_data.get_mut(component_index)
    }

    /// Return one int32 component's raw words.
    pub fn get_int32_component(&self, component_index: usize) -> Option<&[u32]> {
        self.int32_data.get(component_index).map(Vec::as_slice)
    }

    /// Return one int32 component's raw words mutably.
    pub fn get_int32_component_mut(&mut self, component_index: usize) -> Option<&mut Vec<u32>> {
        self.int32_data.get_mut(component_index)
    }

    /// Return one half component's raw words.
    pub fn get_half_component(&self, component_index: usize) -> Option<&[u32]> {
        self.half_data.get(component_index).map(Vec::as_slice)
    }

    /// Return one half component's raw words mutably.
    pub fn get_half_component_mut(&mut self, component_index: usize) -> Option<&mut Vec<u32>> {
        self.half_data.get_mut(component_index)
    }

    /// Allocate component storage for a new instance count.
    pub fn allocate(&mut self, in_num_instances: u32, maintain_existing: bool) {
        self.num_instances = 0;
        if !maintain_existing {
            self.id_to_index_table.clear();
        }
        let new_float_stride = safe_component_stride(in_num_instances.saturating_mul(4));
        let new_int32_stride = safe_component_stride(in_num_instances.saturating_mul(4));
        let new_half_stride = safe_component_stride(in_num_instances.saturating_mul(2));
        let num_floats = self.compiled_data.total_float_components as usize;
        let num_ints = self.compiled_data.total_int32_components as usize;
        let num_halves = self.compiled_data.total_half_components as usize;
        let float_len = (new_float_stride / 4) as usize;
        let int32_len = (new_int32_stride / 4) as usize;
        let half_len = (new_half_stride / 2) as usize;
        let resize_floats = self.float_data.len() != num_floats
            || self
                .float_data
                .iter()
                .any(|component| component.len() != float_len);
        let resize_ints = self.int32_data.len() != num_ints
            || self
                .int32_data
                .iter()
                .any(|component| component.len() != int32_len);
        let resize_halves = self.half_data.len() != num_halves
            || self
                .half_data
                .iter()
                .any(|component| component.len() != half_len);
        if resize_floats {
            self.float_data =
                resize_components(&self.float_data, num_floats, float_len, maintain_existing);
        }
        if resize_ints {
            self.int32_data =
                resize_components(&self.int32_data, num_ints, int32_len, maintain_existing);
        }
        if resize_halves {
            self.half_data =
                resize_components(&self.half_data, num_halves, half_len, maintain_existing);
        }
        self.num_instances_allocated = in_num_instances;
        self.float_stride = new_float_stride;
        self.int32_stride = new_int32_stride;
        self.half_stride = new_half_stride;
    }

    /// Clear all CPU buffers.
    pub fn release_cpu(&mut self) {
        self.num_instances = 0;
        self.num_instances_allocated = 0;
        self.float_stride = 0;
        self.int32_stride = 0;
        self.half_stride = 0;
        self.id_to_index_table.clear();
        self.float_data.clear();
        self.int32_data.clear();
        self.half_data.clear();
    }

    /// Zero all allocated component bytes.
    pub fn zero_cpu_buffers(&mut self) {
        for component in &mut self.float_data {
            component.fill(0);
        }
        for component in &mut self.int32_data {
            component.fill(0);
        }
        for component in &mut self.half_data {
            component.fill(0);
        }
    }

    /// Remove one instance by moving the final instance into its slot.
    pub fn kill_instance(&mut self, instance_index: u32) {
        if instance_index >= self.num_instances {
            return;
        }
        self.num_instances -= 1;
        let last = self.num_instances;
        for component in &mut self.float_data {
            if let Some(value) = component.get(last as usize).copied()
                && let Some(slot) = component.get_mut(instance_index as usize)
            {
                *slot = value;
            }
        }
        for component in &mut self.int32_data {
            if let Some(value) = component.get(last as usize).copied()
                && let Some(slot) = component.get_mut(instance_index as usize)
            {
                *slot = value;
            }
        }
        for component in &mut self.half_data {
            if let Some(value) = component.get(last as usize).copied()
                && let Some(slot) = component.get_mut(instance_index as usize)
            {
                *slot = value;
            }
        }
    }

    /// Copy one instance from another buffer and optionally remove it there.
    pub fn transfer_instance(
        &mut self,
        source: &mut FNiagaraDataBuffer,
        instance_index: i32,
        remove_from_source: bool,
    ) -> i32 {
        if instance_index < 0 || source.num_instances <= instance_index as u32 {
            return -1;
        }
        let old_num_instances = self.num_instances;
        if self.num_instances == self.num_instances_allocated {
            self.allocate(self.num_instances_allocated + 1, true);
        }
        self.set_num_instances(old_num_instances + 1);
        let source_index = instance_index as usize;
        let dest_index = old_num_instances as usize;
        let count = self
            .compiled_data
            .total_float_components
            .min(source.compiled_data.total_float_components) as usize;
        for (component_index, src) in source.float_data.iter().enumerate().take(count) {
            if let Some(dst) = self.float_data.get_mut(component_index) {
                copy_component_value(src, source_index, dst, dest_index);
            }
        }
        let count = self
            .compiled_data
            .total_int32_components
            .min(source.compiled_data.total_int32_components) as usize;
        for (component_index, src) in source.int32_data.iter().enumerate().take(count) {
            if let Some(dst) = self.int32_data.get_mut(component_index) {
                copy_component_value(src, source_index, dst, dest_index);
            }
        }
        let count = self
            .compiled_data
            .total_half_components
            .min(source.compiled_data.total_half_components) as usize;
        for (component_index, src) in source.half_data.iter().enumerate().take(count) {
            if let Some(dst) = self.half_data.get_mut(component_index) {
                copy_component_value(src, source_index, dst, dest_index);
            }
        }
        if remove_from_source {
            source.kill_instance(instance_index as u32);
        }
        old_num_instances as i32
    }

    /// Copy a range of instances into another buffer with the same layout.
    pub fn copy_to(
        &self,
        dest: &mut FNiagaraDataBuffer,
        start_idx: i32,
        dest_start_idx: i32,
        in_num_instances: i32,
    ) {
        if start_idx < 0 || start_idx as u32 >= self.num_instances || dest_start_idx < 0 {
            return;
        }
        let instances_to_copy = if in_num_instances < 0 {
            self.num_instances - start_idx as u32
        } else {
            in_num_instances as u32
        };
        if instances_to_copy == 0 {
            return;
        }
        let new_num_instances = dest_start_idx as u32 + instances_to_copy;
        if new_num_instances >= dest.num_instances_allocated {
            dest.allocate(new_num_instances, true);
        }
        dest.set_num_instances(new_num_instances);
        copy_component_ranges(
            self,
            dest,
            start_idx as u32,
            dest_start_idx as u32,
            instances_to_copy,
        );
    }

    /// Copy a range of instances into a buffer with an unrelated layout.
    pub fn copy_to_unrelated(
        &self,
        dest: &mut FNiagaraDataBuffer,
        start_idx: i32,
        dest_start_idx: i32,
        in_num_instances: i32,
    ) {
        if start_idx < 0 || start_idx as u32 >= self.num_instances || dest_start_idx < 0 {
            return;
        }
        let instances_to_copy = if in_num_instances < 0 {
            self.num_instances - start_idx as u32
        } else {
            in_num_instances as u32
        };
        if instances_to_copy == 0 {
            return;
        }
        let new_num_instances = dest_start_idx as u32 + instances_to_copy;
        if new_num_instances > dest.num_instances_allocated {
            dest.allocate(new_num_instances, true);
        }
        dest.set_num_instances(new_num_instances);
        copy_component_ranges(
            self,
            dest,
            start_idx as u32,
            dest_start_idx as u32,
            instances_to_copy,
        );
    }
}

/// Resize one component array bank while optionally retaining old values.
fn resize_components(
    old: &[Vec<u32>],
    component_count: usize,
    component_len: usize,
    maintain_existing: bool,
) -> Vec<Vec<u32>> {
    let mut result = vec![vec![0u32; component_len]; component_count];
    if maintain_existing {
        for (index, component) in old.iter().enumerate().take(component_count) {
            let copy_len = component.len().min(component_len);
            result[index][..copy_len].copy_from_slice(&component[..copy_len]);
        }
    }
    result
}

/// Copy one instance value when both indices are in range.
fn copy_component_value(source: &[u32], source_index: usize, dest: &mut [u32], dest_index: usize) {
    if let (Some(value), Some(slot)) = (source.get(source_index).copied(), dest.get_mut(dest_index))
    {
        *slot = value;
    }
}

/// Copy all matching component ranges between two buffers.
fn copy_component_ranges(
    source: &FNiagaraDataBuffer,
    dest: &mut FNiagaraDataBuffer,
    source_start: u32,
    dest_start: u32,
    count: u32,
) {
    let float_components = source.float_data.len().min(dest.float_data.len());
    for index in 0..float_components {
        copy_range(
            &source.float_data[index],
            source_start,
            &mut dest.float_data[index],
            dest_start,
            count,
        );
    }
    let int_components = source.int32_data.len().min(dest.int32_data.len());
    for index in 0..int_components {
        copy_range(
            &source.int32_data[index],
            source_start,
            &mut dest.int32_data[index],
            dest_start,
            count,
        );
    }
    let half_components = source.half_data.len().min(dest.half_data.len());
    for index in 0..half_components {
        copy_range(
            &source.half_data[index],
            source_start,
            &mut dest.half_data[index],
            dest_start,
            count,
        );
    }
}

/// Copy a slice between two component arrays.
fn copy_range(source: &[u32], source_start: u32, dest: &mut [u32], dest_start: u32, count: u32) {
    let source_start = source_start as usize;
    let dest_start = dest_start as usize;
    let count = count as usize;
    if source_start + count > source.len() || dest_start + count > dest.len() {
        return;
    }
    dest[dest_start..dest_start + count]
        .copy_from_slice(&source[source_start..source_start + count]);
}

/// CPU-side collection of simulation data buffers and persistent ID state.
pub struct FNiagaraDataSet {
    pub(crate) compiled_data: Arc<FNiagaraDataSetCompiledData>,
    pub(crate) data: Vec<FNiagaraDataBuffer>,
    pub(crate) current_data: Option<usize>,
    pub(crate) destination_data: Option<usize>,
    pub(crate) free_ids_table: Vec<i32>,
    pub(crate) spawned_ids_table: Vec<i32>,
    pub(crate) num_free_ids: i32,
    pub(crate) max_used_id: i32,
    pub(crate) num_spawned_ids: i32,
    pub(crate) id_acquire_tag: i32,
    initialized: bool,
}

impl Default for FNiagaraDataSet {
    /// Create an uninitialized data set with an empty layout.
    fn default() -> Self {
        Self {
            compiled_data: Arc::new(FNiagaraDataSetCompiledData::default()),
            data: Vec::new(),
            current_data: None,
            destination_data: None,
            free_ids_table: Vec::new(),
            spawned_ids_table: Vec::new(),
            num_free_ids: 0,
            max_used_id: -1,
            num_spawned_ids: 0,
            id_acquire_tag: 0,
            initialized: false,
        }
    }
}

impl FNiagaraDataSet {
    /// Create an uninitialized data set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the data set with a compiled layout and minimum buffer count.
    pub fn init(
        &mut self,
        compiled_data: Option<Arc<FNiagaraDataSetCompiledData>>,
        default_num_buffers: usize,
    ) {
        self.compiled_data =
            compiled_data.unwrap_or_else(|| Arc::new(FNiagaraDataSetCompiledData::default()));
        while self.data.len() < default_num_buffers {
            self.data
                .push(FNiagaraDataBuffer::new(self.compiled_data.clone()));
        }
        for buffer in &mut self.data {
            buffer.compiled_data = self.compiled_data.clone();
        }
        if self.initialized {
            self.reset();
        } else {
            self.reset_buffers_internal();
            self.initialized = true;
        }
    }

    /// Return the compiled layout.
    pub fn get_compiled_data(&self) -> &Arc<FNiagaraDataSetCompiledData> {
        &self.compiled_data
    }

    /// Return the simulation target.
    pub fn get_sim_target(&self) -> ENiagaraSimTarget {
        self.compiled_data.sim_target
    }

    /// Return whether persistent IDs are required.
    pub fn requires_persistent_ids(&self) -> bool {
        self.compiled_data.requires_persistent_ids
    }

    /// Return the number of float components.
    pub fn get_num_float_components(&self) -> u32 {
        self.compiled_data.total_float_components
    }

    /// Return the number of int32 components.
    pub fn get_num_int32_components(&self) -> u32 {
        self.compiled_data.total_int32_components
    }

    /// Return the number of half components.
    pub fn get_num_half_components(&self) -> u32 {
        self.compiled_data.total_half_components
    }

    /// Return the current simulation buffer.
    pub fn get_current_data(&self) -> Option<&FNiagaraDataBuffer> {
        self.current_data.and_then(|index| self.data.get(index))
    }

    /// Return the current simulation buffer mutably.
    pub fn get_current_data_mut(&mut self) -> Option<&mut FNiagaraDataBuffer> {
        let index = self.current_data?;
        self.data.get_mut(index)
    }

    /// Transfer one instance from `self`'s current buffer into `dest`'s current buffer.
    pub fn transfer_instance_to(
        &mut self,
        dest: &mut FNiagaraDataSet,
        instance_index: i32,
        remove_from_source: bool,
    ) -> i32 {
        let Some(src_buf) = self.get_current_data_mut() else {
            return -1;
        };
        let Some(dst_buf) = dest.get_current_data_mut() else {
            return -1;
        };
        dst_buf.transfer_instance(src_buf, instance_index, remove_from_source)
    }

    /// Copy instances from `self`'s current buffer into `dest`'s current buffer.
    pub fn copy_to(
        &self,
        dest: &mut FNiagaraDataSet,
        start_idx: i32,
        num_instances: i32,
        reset_destination_data: bool,
    ) {
        let Some(src_buf) = self.get_current_data() else {
            return;
        };
        let Some(dst_buf) = dest.get_current_data_mut() else {
            return;
        };
        if reset_destination_data {
            dst_buf.set_num_instances(0);
        }
        let dest_start = dst_buf.get_num_instances() as i32;
        src_buf.copy_to(dst_buf, start_idx, dest_start, num_instances);
    }

    /// Return the destination simulation buffer.
    pub fn get_destination_data(&self) -> Option<&FNiagaraDataBuffer> {
        self.destination_data.and_then(|index| self.data.get(index))
    }

    /// Return the destination simulation buffer mutably.
    pub fn get_destination_data_mut(&mut self) -> Option<&mut FNiagaraDataBuffer> {
        let index = self.destination_data?;
        self.data.get_mut(index)
    }

    /// Reset all buffers and persistent ID state.
    pub fn reset(&mut self) {
        self.reset_buffers();
    }

    /// Reset the CPU buffers.
    pub fn reset_buffers(&mut self) {
        self.reset_buffers_internal();
    }

    /// Reset buffers and start with a fresh current frame.
    fn reset_buffers_internal(&mut self) {
        self.current_data = None;
        self.destination_data = None;
        self.free_ids_table.clear();
        self.spawned_ids_table.clear();
        self.num_free_ids = 0;
        self.max_used_id = -1;
        self.num_spawned_ids = 0;
        let _ = self.begin_simulate(false);
        let _ = self.end_simulate(true);
    }

    /// Return or create a free buffer index.
    fn allocate_buffer_index(&mut self) -> usize {
        for index in 0..self.data.len() {
            if self.current_data != Some(index) {
                return index;
            }
        }
        self.data
            .push(FNiagaraDataBuffer::new(self.compiled_data.clone()));
        self.data.len() - 1
    }

    /// Begin writing a simulation frame into the destination buffer.
    pub fn begin_simulate(
        &mut self,
        reset_destination_data: bool,
    ) -> Result<&mut FNiagaraDataBuffer, String> {
        if self.destination_data.is_some() {
            return Err("Niagara destination buffer is already active".into());
        }
        let index = self.allocate_buffer_index();
        self.destination_data = Some(index);
        if reset_destination_data && let Some(buffer) = self.data.get_mut(index) {
            buffer.set_num_instances(0);
            buffer.id_to_index_table.clear();
        }
        self.data
            .get_mut(index)
            .ok_or_else(|| "Niagara destination buffer is missing".to_string())
    }

    /// Finish the simulation frame and optionally publish it as current.
    pub fn end_simulate(&mut self, set_current_data: bool) -> Result<(), String> {
        let Some(index) = self.destination_data else {
            return Err("Niagara simulation has no destination buffer".into());
        };
        if set_current_data {
            self.current_data = Some(index);
        }
        self.destination_data = None;
        Ok(())
    }

    /// Allocate the destination buffer for an instance count.
    pub fn allocate(&mut self, num_instances: i32, maintain_existing: bool) -> Result<(), String> {
        let Some(dest_index) = self.destination_data else {
            return Err("Niagara allocate requires an active destination buffer".into());
        };
        if num_instances < 0 {
            return Err(format!("Negative Niagara instance count {num_instances}"));
        }
        let num_instances = num_instances as u32;
        let current_index = self.current_data;
        if let Some(dest) = self.data.get_mut(dest_index) {
            dest.allocate(num_instances, false);
        }
        if maintain_existing
            && let Some(current_index) = current_index
            && current_index != dest_index
        {
            if current_index < dest_index {
                let (low, high) = self.data.split_at_mut(dest_index);
                let current_buffer = &low[current_index];
                let dest_buffer = &mut high[0];
                let current_num_instances = current_buffer.num_instances;
                current_buffer.copy_to(dest_buffer, 0, 0, current_num_instances as i32);
            } else {
                let (low, high) = self.data.split_at_mut(current_index);
                let dest_buffer = &mut low[dest_index];
                let current_buffer = &high[0];
                let current_num_instances = current_buffer.num_instances;
                current_buffer.copy_to(dest_buffer, 0, 0, current_num_instances as i32);
            }
        }
        if self.requires_persistent_ids() {
            let existing_num_ids = self
                .data
                .get(current_index.unwrap_or(dest_index))
                .map(|buffer| buffer.id_to_index_table.len() as i32)
                .unwrap_or(0);
            let num_used_ids = self.max_used_id + 1;
            let mut required_ids = num_used_ids.max(num_instances as i32).max(existing_num_ids);
            if required_ids > existing_num_ids {
                let new_num_ids = (required_ids - existing_num_ids) as usize;
                self.free_ids_table
                    .resize(self.free_ids_table.len() + new_num_ids, 0);
                for new_free_id in (existing_num_ids..required_ids).rev() {
                    let slot = self.num_free_ids.max(0) as usize;
                    if let Some(value) = self.free_ids_table.get_mut(slot) {
                        *value = new_free_id;
                    }
                    self.num_free_ids = self.num_free_ids.saturating_add(1);
                }
            } else {
                required_ids = existing_num_ids;
            }
            if let Some(dest) = self.data.get_mut(dest_index) {
                dest.id_to_index_table = vec![-1i32; required_ids.max(0) as usize];
            }
            self.max_used_id = -1;
        }
        Ok(())
    }
}
