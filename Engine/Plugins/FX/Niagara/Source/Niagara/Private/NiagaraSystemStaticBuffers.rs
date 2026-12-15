/// Shared CPU and GPU float buffers for a Niagara system.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraSystemStaticBuffers {
    b_finalized: bool,
    cpu_float_buffer: Vec<f32>,
    gpu_float_resource: Vec<f32>,
}

impl FNiagaraSystemStaticBuffers {
    /// Create an unfinalized static buffer set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Mark the buffers as finalized before GPU resource creation.
    pub fn finalize(&mut self) {
        assert!(!self.b_finalized, "Static buffers are already finalized");
        self.b_finalized = true;
    }

    /// Return whether the buffer set has been finalized.
    pub fn is_finalized(&self) -> bool {
        self.b_finalized
    }

    /// Append float data for CPU access and return its element offset.
    pub fn add_cpu_data(&mut self, in_float_data: &[f32]) -> u32 {
        assert!(!self.b_finalized, "Cannot add CPU data after finalization");
        if let Some(index) = find_float_offset(&self.cpu_float_buffer, in_float_data) {
            return index;
        }
        let out_index = self.cpu_float_buffer.len() as u32;
        self.cpu_float_buffer.extend_from_slice(in_float_data);
        out_index
    }

    /// Append float data for GPU access and return its element offset.
    pub fn add_gpu_data(&mut self, in_float_data: &[f32]) -> u32 {
        assert!(!self.b_finalized, "Cannot add GPU data after finalization");
        if let Some(index) = find_float_offset(&self.gpu_float_resource, in_float_data) {
            return index;
        }
        let out_index = self.gpu_float_resource.len() as u32;
        self.gpu_float_resource.extend_from_slice(in_float_data);
        out_index
    }

    /// Return the CPU float buffer.
    pub fn get_cpu_float_buffer(&self) -> &[f32] {
        &self.cpu_float_buffer
    }

    /// Return the GPU float resource contents.
    pub fn get_gpu_float_resource(&self) -> &[f32] {
        &self.gpu_float_resource
    }
}

/// Find an existing float slice offset, including empty-slice matches.
fn find_float_offset(buffer: &[f32], needle: &[f32]) -> Option<u32> {
    if buffer.len() < needle.len() {
        return None;
    }
    (0..=buffer.len() - needle.len()).find_map(|index| {
        (buffer.get(index..index + needle.len()) == Some(needle)).then_some(index as u32)
    })
}
