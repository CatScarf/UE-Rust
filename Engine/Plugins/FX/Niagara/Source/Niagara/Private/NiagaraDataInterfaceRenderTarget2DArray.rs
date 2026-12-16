use crate::niagara_data_interface_rw::{FNDIGpuComputeDispatchArgsGenContext, INDEX_NONE_U32};

/// Render-target format options matching UE `ETextureRenderTargetFormat`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ERenderTarget2DArrayFormat {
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

/// Texture filtering mode matching UE `TextureFilter`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ERenderTarget2DArrayFilter {
    #[default]
    Default,
    Nearest,
    Bilinear,
    Trilinear,
}

/// Per-instance 2D render-target array state (`FRenderTarget2DArrayRWInstanceData`).
#[derive(Clone, Debug, PartialEq)]
pub struct FRenderTarget2DArrayRWInstanceData {
    pub size: [i32; 3],
    pub format: ERenderTarget2DArrayFormat,
    pub filter: ERenderTarget2DArrayFilter,
    pub b_managed_texture: bool,
    pub mip_levels: i32,
    pub b_wrote_this_frame: bool,
    pub b_read_this_frame: bool,
    texels: Vec<[f32; 4]>,
}

impl Default for FRenderTarget2DArrayRWInstanceData {
    /// Construct a default zero-sized 2D render-target array instance.
    fn default() -> Self {
        Self {
            size: [0, 0, 0],
            format: ERenderTarget2DArrayFormat::RGBA16f,
            filter: ERenderTarget2DArrayFilter::Default,
            b_managed_texture: true,
            mip_levels: 1,
            b_wrote_this_frame: false,
            b_read_this_frame: false,
            texels: Vec::new(),
        }
    }
}

impl FRenderTarget2DArrayRWInstanceData {
    /// Resize the 2D array to `(width, height, slices)` and compute full mip count.
    pub fn set_size(&mut self, size: [i32; 3]) -> bool {
        if size[0] <= 0 || size[1] <= 0 || size[2] <= 0 {
            return false;
        }
        let total = (size[0] as usize)
            .saturating_mul(size[1] as usize)
            .saturating_mul(size[2] as usize);
        self.size = size;
        let max_dim = size[0].max(size[1]) as u32;
        self.mip_levels = (32 - max_dim.leading_zeros()) as i32;
        self.texels.clear();
        self.texels.resize(total, [0.0; 4]);
        true
    }

    /// Return the current dimensions `(width, height, slices)`.
    pub fn get_size(&self) -> [i32; 3] {
        self.size
    }

    /// Return the number of mip levels for the current resolution.
    pub fn get_num_mip_levels(&self) -> i32 {
        self.mip_levels
    }

    /// Write an RGBA value to `(x, y, slice)` and mark the array written this frame.
    pub fn store_texel(&mut self, x: i32, y: i32, slice: i32, rgba: [f32; 4]) -> bool {
        if x < 0
            || y < 0
            || slice < 0
            || x >= self.size[0]
            || y >= self.size[1]
            || slice >= self.size[2]
        {
            return false;
        }
        let idx = (x as usize)
            + (y as usize) * (self.size[0] as usize)
            + (slice as usize) * (self.size[0] as usize) * (self.size[1] as usize);
        if let Some(slot) = self.texels.get_mut(idx) {
            *slot = rgba;
            self.b_wrote_this_frame = true;
            return true;
        }
        false
    }

    /// Load a discrete RGBA texel at `(x, y, slice)` with zero fallback out of bounds.
    pub fn load_texel(&mut self, x: i32, y: i32, slice: i32) -> [f32; 4] {
        self.b_read_this_frame = true;
        if x < 0
            || y < 0
            || slice < 0
            || x >= self.size[0]
            || y >= self.size[1]
            || slice >= self.size[2]
        {
            return [0.0; 4];
        }
        let idx = (x as usize)
            + (y as usize) * (self.size[0] as usize)
            + (slice as usize) * (self.size[0] as usize) * (self.size[1] as usize);
        self.texels.get(idx).copied().unwrap_or([0.0; 4])
    }

    /// Sample normalized UV coordinates `(u, v)` from `slice` using bilinear interpolation.
    pub fn sample_bilinear(&mut self, uv: [f32; 2], slice: i32) -> [f32; 4] {
        self.b_read_this_frame = true;
        if self.size[0] <= 0 || self.size[1] <= 0 || slice < 0 || slice >= self.size[2] {
            return [0.0; 4];
        }
        let fx = uv[0].clamp(0.0, 1.0) * (self.size[0] as f32) - 0.5;
        let fy = uv[1].clamp(0.0, 1.0) * (self.size[1] as f32) - 0.5;
        let x0 = (fx.floor() as i32).clamp(0, self.size[0] - 1);
        let y0 = (fy.floor() as i32).clamp(0, self.size[1] - 1);
        let x1 = (x0 + 1).min(self.size[0] - 1);
        let y1 = (y0 + 1).min(self.size[1] - 1);
        let tx = (fx - fx.floor()).clamp(0.0, 1.0);
        let ty = (fy - fy.floor()).clamp(0.0, 1.0);

        let c00 = self.load_texel(x0, y0, slice);
        let c10 = self.load_texel(x1, y0, slice);
        let c01 = self.load_texel(x0, y1, slice);
        let c11 = self.load_texel(x1, y1, slice);
        let top = lerp4(c00, c10, tx);
        let bot = lerp4(c01, c11, tx);
        lerp4(top, bot, ty)
    }

    /// Populate direct 3D dispatch dimensions `(width, height, slices)` on `context`.
    pub fn get_dispatch_args(&self, context: &mut FNDIGpuComputeDispatchArgsGenContext) {
        context.set_direct(self.size, INDEX_NONE_U32);
    }

    /// Reset per-frame read/write tracking flags at post-simulate.
    pub fn post_simulate(&mut self) {
        self.b_wrote_this_frame = false;
        self.b_read_this_frame = false;
    }
}

/// Render target 2D array data interface matching `UNiagaraDataInterfaceRenderTarget2DArray`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceRenderTarget2DArray {
    pub size: [i32; 3],
    pub override_format: ERenderTarget2DArrayFormat,
    pub override_filter: ERenderTarget2DArrayFilter,
    pub b_inherit_user_parameter_settings: bool,
    pub b_override_format: bool,
}

impl Default for UNiagaraDataInterfaceRenderTarget2DArray {
    /// Construct a default 256x256x1 RGBA16f render-target 2D array data interface.
    fn default() -> Self {
        Self {
            size: [256, 256, 1],
            override_format: ERenderTarget2DArrayFormat::RGBA16f,
            override_filter: ERenderTarget2DArrayFilter::Default,
            b_inherit_user_parameter_settings: false,
            b_override_format: false,
        }
    }
}

impl UNiagaraDataInterfaceRenderTarget2DArray {
    /// Initialize per-instance storage using configured size, format, and filter settings.
    pub fn init_per_instance_data(&self) -> FRenderTarget2DArrayRWInstanceData {
        let mut data = FRenderTarget2DArrayRWInstanceData {
            format: self.override_format,
            filter: self.override_filter,
            b_managed_texture: !self.b_inherit_user_parameter_settings,
            ..FRenderTarget2DArrayRWInstanceData::default()
        };
        let _ = data.set_size(self.size);
        data
    }
}

/// Linearly interpolate two RGBA texels.
fn lerp4(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
}
