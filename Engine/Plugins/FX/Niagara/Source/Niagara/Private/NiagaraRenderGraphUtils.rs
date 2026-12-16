/// Pooled RDG read/write buffer wrapper matching UE `FNiagaraPooledRWBuffer`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraPooledRWBuffer {
    pub resource_name: String,
    pub pixel_format: String,
    pub bytes_per_element: u32,
    pub num_elements: u32,
    pub num_bytes: usize,
    pub allocated: bool,
    pub transient_buffer_registered: bool,
    pub transient_srv_created: bool,
    pub transient_uav_created: bool,
}

impl FNiagaraPooledRWBuffer {
    /// Allocate pooled buffer and register initial transient handle (`InitializeInternal`).
    pub fn initialize(
        &mut self,
        resource_name: impl Into<String>,
        pixel_format: impl Into<String>,
        bytes_per_element: u32,
        num_elements: u32,
    ) {
        self.release();
        self.resource_name = resource_name.into();
        self.pixel_format = pixel_format.into();
        self.bytes_per_element = bytes_per_element;
        self.num_elements = num_elements;
        self.num_bytes = (bytes_per_element as usize) * (num_elements as usize);
        self.allocated = true;
        self.transient_buffer_registered = true;
    }

    /// Release backing buffer and reset memory stats matching `Release`.
    pub fn release(&mut self) {
        self.num_bytes = 0;
        self.allocated = false;
        self.pixel_format = "PF_Unknown".to_string();
        self.end_graph_usage();
    }

    /// Return whether buffer is currently allocated matching `IsValid`.
    pub fn is_valid(&self) -> bool {
        self.allocated
    }

    /// Lazily register external buffer in current RDG pass (`GetOrCreateBuffer`).
    pub fn get_or_create_buffer(&mut self) -> bool {
        if !self.allocated {
            return false;
        }
        self.transient_buffer_registered = true;
        true
    }

    /// Lazily create RDG SRV handle (`GetOrCreateSRV`).
    pub fn get_or_create_srv(&mut self) -> bool {
        if !self.get_or_create_buffer() {
            return false;
        }
        self.transient_srv_created = true;
        true
    }

    /// Lazily create RDG UAV handle (`GetOrCreateUAV`).
    pub fn get_or_create_uav(&mut self) -> bool {
        if !self.get_or_create_buffer() {
            return false;
        }
        self.transient_uav_created = true;
        true
    }

    /// Clear transient per-frame RDG handles matching `EndGraphUsage`.
    pub fn end_graph_usage(&mut self) {
        self.transient_buffer_registered = false;
        self.transient_srv_created = false;
        self.transient_uav_created = false;
    }
}

/// Texture dimension descriptor checked by `FNiagaraPooledRWTexture::CopyToTexture`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FPooledTextureDesc {
    pub is_texture_3d: bool,
    pub format: String,
    pub extent: [u32; 2],
    pub depth: u32,
    pub num_mips: u32,
    pub array_size: u32,
    pub bytes_per_pixel: usize,
}

/// Pooled RDG read/write texture wrapper matching UE `FNiagaraPooledRWTexture`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraPooledRWTexture {
    pub resource_name: String,
    pub desc: FPooledTextureDesc,
    pub num_bytes: usize,
    pub allocated: bool,
    pub transient_texture_registered: bool,
    pub transient_srv_created: bool,
    pub transient_uav_created: bool,
    pub copy_pass_count: u32,
}

impl FNiagaraPooledRWTexture {
    /// Allocate pooled texture and record memory footprint (`InitializeInternal`).
    pub fn initialize(&mut self, resource_name: impl Into<String>, desc: FPooledTextureDesc) {
        self.release();
        let voxels = (desc.extent[0] as usize)
            * (desc.extent[1] as usize)
            * (desc.depth.max(1) as usize)
            * (desc.array_size.max(1) as usize);
        self.num_bytes = voxels * desc.bytes_per_pixel;
        self.resource_name = resource_name.into();
        self.desc = desc;
        self.allocated = true;
        self.transient_texture_registered = true;
    }

    /// Release texture and zero tracked GPU memory (`Release`).
    pub fn release(&mut self) {
        self.num_bytes = 0;
        self.allocated = false;
        self.end_graph_usage();
    }

    /// Validate destination 3D texture compatibility and record copy pass (`CopyToTexture`).
    pub fn copy_to_texture(&mut self, dest_desc: &FPooledTextureDesc) -> bool {
        if !self.allocated
            || !dest_desc.is_texture_3d
            || dest_desc.format != self.desc.format
            || dest_desc.extent != self.desc.extent
            || dest_desc.depth != self.desc.depth
        {
            return false;
        }
        self.transient_texture_registered = true;
        self.copy_pass_count += 1;
        true
    }

    /// Clear transient per-frame RDG handles matching `EndGraphUsage`.
    pub fn end_graph_usage(&mut self) {
        self.transient_texture_registered = false;
        self.transient_srv_created = false;
        self.transient_uav_created = false;
    }
}
