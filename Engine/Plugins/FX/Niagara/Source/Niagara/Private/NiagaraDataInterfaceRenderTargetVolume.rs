/// Texture sampling filter mode for `UNiagaraDataInterfaceRenderTargetVolume`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraVolumeFilter {
    #[default]
    Bilinear,
    Nearest,
}

/// Pixel format selection for 3D render target volumes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraVolumeFormat {
    R8,
    RG8,
    RGBA8,
    R16f,
    RG16f,
    #[default]
    RGBA16f,
    R32f,
    RG32f,
    RGBA32f,
}

impl ENiagaraVolumeFormat {
    /// Return bytes per voxel for memory accounting.
    pub const fn bytes_per_voxel(self) -> usize {
        match self {
            Self::R8 => 1,
            Self::RG8 | Self::R16f => 2,
            Self::RGBA8 | Self::RG16f | Self::R32f => 4,
            Self::RGBA16f | Self::RG32f => 8,
            Self::RGBA32f => 16,
        }
    }
}

/// Per-instance 3D render target volume state supporting CPU simulation, sampling, and SimCache.
#[derive(Clone, Debug, PartialEq)]
pub struct FRenderTargetVolumeRWInstanceData {
    pub size: [i32; 3],
    pub format: ENiagaraVolumeFormat,
    pub filter: ENiagaraVolumeFilter,
    pub mip_levels: i32,
    pub b_wrote_this_frame: bool,
    pub b_read_this_frame: bool,
    voxels: Vec<[f32; 4]>,
}

impl Default for FRenderTargetVolumeRWInstanceData {
    /// Construct an empty zero-sized volume instance.
    fn default() -> Self {
        Self {
            size: [0, 0, 0],
            format: ENiagaraVolumeFormat::RGBA16f,
            filter: ENiagaraVolumeFilter::Bilinear,
            mip_levels: 0,
            b_wrote_this_frame: false,
            b_read_this_frame: false,
            voxels: Vec::new(),
        }
    }
}

impl FRenderTargetVolumeRWInstanceData {
    /// Allocate a 3D RGBA voxel grid of dimensions `size`.
    pub fn new(size: [i32; 3], format: ENiagaraVolumeFormat, filter: ENiagaraVolumeFilter) -> Self {
        let mut inst = Self {
            format,
            filter,
            ..Default::default()
        };
        inst.set_size(size);
        inst
    }

    /// Resize the 3D volume, clearing voxels and updating mip level count.
    pub fn set_size(&mut self, size: [i32; 3]) {
        let sx = size[0].max(0);
        let sy = size[1].max(0);
        let sz = size[2].max(0);
        self.size = [sx, sy, sz];
        let max_dim = sx.max(sy).max(sz) as u32;
        self.mip_levels = if max_dim == 0 {
            0
        } else {
            (u32::BITS - max_dim.leading_zeros()) as i32
        };
        let total = (sx as usize)
            .saturating_mul(sy as usize)
            .saturating_mul(sz as usize);
        self.voxels = vec![[0.0; 4]; total];
    }

    /// Compute estimated GPU memory footprint in bytes.
    pub fn memory_bytes(&self) -> usize {
        self.voxels
            .len()
            .saturating_mul(self.format.bytes_per_voxel())
    }

    /// Convert `(x, y, z)` voxel coordinates into a linear buffer index.
    fn voxel_index(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        if x < 0 || y < 0 || z < 0 || x >= self.size[0] || y >= self.size[1] || z >= self.size[2] {
            return None;
        }
        let sx = self.size[0] as usize;
        let sy = self.size[1] as usize;
        Some((z as usize) * sx * sy + (y as usize) * sx + (x as usize))
    }

    /// Store an RGBA value at integer voxel coordinates `(x, y, z)`.
    pub fn set_value(&mut self, x: i32, y: i32, z: i32, value: [f32; 4]) -> bool {
        let Some(idx) = self.voxel_index(x, y, z) else {
            return false;
        };
        self.voxels[idx] = value;
        self.b_wrote_this_frame = true;
        true
    }

    /// Load an RGBA value at integer voxel coordinates `(x, y, z)`.
    pub fn get_value(&mut self, x: i32, y: i32, z: i32) -> [f32; 4] {
        self.b_read_this_frame = true;
        self.voxel_index(x, y, z)
            .and_then(|idx| self.voxels.get(idx).copied())
            .unwrap_or([0.0; 4])
    }

    /// Sample the 3D volume at normalized `uvw` coordinates using nearest or trilinear filtering.
    pub fn sample_volume(&mut self, uvw: [f32; 3]) -> [f32; 4] {
        self.b_read_this_frame = true;
        if self.size[0] <= 0 || self.size[1] <= 0 || self.size[2] <= 0 {
            return [0.0; 4];
        }
        let fx = uvw[0].clamp(0.0, 1.0) * (self.size[0] as f32) - 0.5;
        let fy = uvw[1].clamp(0.0, 1.0) * (self.size[1] as f32) - 0.5;
        let fz = uvw[2].clamp(0.0, 1.0) * (self.size[2] as f32) - 0.5;

        if self.filter == ENiagaraVolumeFilter::Nearest {
            let ix = fx.round().clamp(0.0, (self.size[0] - 1) as f32) as i32;
            let iy = fy.round().clamp(0.0, (self.size[1] - 1) as f32) as i32;
            let iz = fz.round().clamp(0.0, (self.size[2] - 1) as f32) as i32;
            return self
                .voxel_index(ix, iy, iz)
                .map_or([0.0; 4], |idx| self.voxels[idx]);
        }

        let x0 = fx.floor() as i32;
        let y0 = fy.floor() as i32;
        let z0 = fz.floor() as i32;
        let tx = (fx - x0 as f32).clamp(0.0, 1.0);
        let ty = (fy - y0 as f32).clamp(0.0, 1.0);
        let tz = (fz - z0 as f32).clamp(0.0, 1.0);

        let sample_clamped = |x: i32, y: i32, z: i32| -> [f32; 4] {
            let cx = x.clamp(0, self.size[0] - 1);
            let cy = y.clamp(0, self.size[1] - 1);
            let cz = z.clamp(0, self.size[2] - 1);
            self.voxel_index(cx, cy, cz)
                .map_or([0.0; 4], |idx| self.voxels[idx])
        };

        let c000 = sample_clamped(x0, y0, z0);
        let c100 = sample_clamped(x0 + 1, y0, z0);
        let c010 = sample_clamped(x0, y0 + 1, z0);
        let c110 = sample_clamped(x0 + 1, y0 + 1, z0);
        let c001 = sample_clamped(x0, y0, z0 + 1);
        let c101 = sample_clamped(x0 + 1, y0, z0 + 1);
        let c011 = sample_clamped(x0, y0 + 1, z0 + 1);
        let c111 = sample_clamped(x0 + 1, y0 + 1, z0 + 1);

        let mut out = [0.0f32; 4];
        for c in 0..4 {
            let x00 = c000[c] + (c100[c] - c000[c]) * tx;
            let x10 = c010[c] + (c110[c] - c010[c]) * tx;
            let x01 = c001[c] + (c101[c] - c001[c]) * tx;
            let x11 = c011[c] + (c111[c] - c011[c]) * tx;
            let y0v = x00 + (x10 - x00) * ty;
            let y1v = x01 + (x11 - x01) * ty;
            out[c] = y0v + (y1v - y0v) * tz;
        }
        out
    }

    /// Clear all voxels to `fill_color`.
    pub fn clear(&mut self, fill_color: [f32; 4]) {
        self.voxels.fill(fill_color);
        self.b_wrote_this_frame = true;
    }

    /// Snapshot all voxel values for SimCache persistence.
    pub fn snapshot(&self) -> Vec<[f32; 4]> {
        self.voxels.clone()
    }

    /// Restore voxel values from a SimCache snapshot.
    pub fn restore(&mut self, size: [i32; 3], voxels: &[[f32; 4]]) -> bool {
        let expected = (size[0].max(0) as usize)
            .saturating_mul(size[1].max(0) as usize)
            .saturating_mul(size[2].max(0) as usize);
        if voxels.len() != expected {
            return false;
        }
        self.set_size(size);
        self.voxels.copy_from_slice(voxels);
        true
    }
}

/// Niagara Data Interface for 3D Render Target Volumes matching UE `UNiagaraDataInterfaceRenderTargetVolume`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceRenderTargetVolume {
    pub size: [i32; 3],
    pub override_render_target_format: ENiagaraVolumeFormat,
    pub override_render_target_filter: ENiagaraVolumeFilter,
    pub b_inherit_user_parameter_settings: bool,
    pub b_override_format: bool,
    pub render_target_user_parameter: String,
}

impl Default for UNiagaraDataInterfaceRenderTargetVolume {
    /// Construct a volume render target DI with UE 6 default 32x32x32 RGBA16f configuration.
    fn default() -> Self {
        Self {
            size: [32, 32, 32],
            override_render_target_format: ENiagaraVolumeFormat::RGBA16f,
            override_render_target_filter: ENiagaraVolumeFilter::Bilinear,
            b_inherit_user_parameter_settings: false,
            b_override_format: false,
            render_target_user_parameter: String::new(),
        }
    }
}

impl UNiagaraDataInterfaceRenderTargetVolume {
    /// Construct a volume render target DI with explicit dimensions and format.
    pub fn new(size: [i32; 3], format: ENiagaraVolumeFormat) -> Self {
        Self {
            size,
            override_render_target_format: format,
            b_override_format: true,
            ..Default::default()
        }
    }

    /// Allocate per-instance volume render target data.
    pub fn init_per_instance_data(&self) -> FRenderTargetVolumeRWInstanceData {
        FRenderTargetVolumeRWInstanceData::new(
            self.size,
            self.override_render_target_format,
            self.override_render_target_filter,
        )
    }

    /// Reset per-frame read/write tracking flags at tick start.
    pub fn per_instance_tick(&self, inst: &mut FRenderTargetVolumeRWInstanceData) {
        inst.b_wrote_this_frame = false;
        inst.b_read_this_frame = false;
    }
}
