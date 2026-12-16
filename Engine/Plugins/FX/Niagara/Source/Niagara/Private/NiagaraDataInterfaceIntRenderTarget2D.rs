use crate::niagara_data_interface_rw::{FNDIGpuComputeDispatchArgsGenContext, INDEX_NONE_U32};

/// Per-instance integer 2D render target state (`FNDIIntRenderTarget2DInstanceData`).
#[derive(Clone, Debug, PartialEq)]
pub struct FNDIIntRenderTarget2DInstanceData {
    pub size: [i32; 2],
    pub b_managed_texture: bool,
    pub b_wrote_this_frame: bool,
    pub b_read_this_frame: bool,
    pub preview_display_range: [f32; 2],
    texels: Vec<i32>,
}

impl Default for FNDIIntRenderTarget2DInstanceData {
    /// Construct an empty integer 2D render target instance.
    fn default() -> Self {
        Self {
            size: [0, 0],
            b_managed_texture: true,
            b_wrote_this_frame: false,
            b_read_this_frame: false,
            preview_display_range: [0.0, 255.0],
            texels: Vec::new(),
        }
    }
}

impl FNDIIntRenderTarget2DInstanceData {
    /// Resize the integer 2D render target and zero-initialize all texels.
    pub fn set_size(&mut self, width: i32, height: i32) -> bool {
        if width <= 0 || height <= 0 {
            return false;
        }
        let total = (width as usize).saturating_mul(height as usize);
        self.size = [width, height];
        self.texels.clear();
        self.texels.resize(total, 0);
        true
    }

    /// Return current dimensions `[width, height]`.
    pub fn get_size(&self) -> [i32; 2] {
        self.size
    }

    /// Return `[width, height, 1/width, 1/height]` matching `TextureSizeAndInvSize`.
    pub fn texture_size_and_inv_size(&self) -> [f32; 4] {
        let w = self.size[0].max(1) as f32;
        let h = self.size[1].max(1) as f32;
        [w, h, 1.0 / w, 1.0 / h]
    }

    /// Fill all texels with `clear_value`.
    pub fn clear(&mut self, clear_value: i32) {
        self.texels.fill(clear_value);
        self.b_wrote_this_frame = true;
    }

    /// Compute the flat texel index for `(x, y)` if in bounds.
    fn texel_index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.size[0] || y >= self.size[1] {
            return None;
        }
        Some((x as usize) + (y as usize) * (self.size[0] as usize))
    }

    /// Store an integer value at `(x, y)`.
    pub fn store_int(&mut self, x: i32, y: i32, value: i32) -> bool {
        if let Some(idx) = self.texel_index(x, y)
            && let Some(slot) = self.texels.get_mut(idx)
        {
            *slot = value;
            self.b_wrote_this_frame = true;
            return true;
        }
        false
    }

    /// Load an integer value at `(x, y)`, returning `0` if out of bounds.
    pub fn load_int(&mut self, x: i32, y: i32) -> i32 {
        self.b_read_this_frame = true;
        self.texel_index(x, y)
            .and_then(|idx| self.texels.get(idx).copied())
            .unwrap_or(0)
    }

    /// Perform an atomic-style wrapping add at `(x, y)` returning the previous value.
    pub fn atomic_add(&mut self, x: i32, y: i32, delta: i32) -> Option<i32> {
        let idx = self.texel_index(x, y)?;
        let slot = self.texels.get_mut(idx)?;
        let prev = *slot;
        *slot = prev.wrapping_add(delta);
        self.b_wrote_this_frame = true;
        Some(prev)
    }

    /// Perform an atomic-style minimum at `(x, y)` returning the previous value.
    pub fn atomic_min(&mut self, x: i32, y: i32, value: i32) -> Option<i32> {
        let idx = self.texel_index(x, y)?;
        let slot = self.texels.get_mut(idx)?;
        let prev = *slot;
        *slot = prev.min(value);
        self.b_wrote_this_frame = true;
        Some(prev)
    }

    /// Perform an atomic-style maximum at `(x, y)` returning the previous value.
    pub fn atomic_max(&mut self, x: i32, y: i32, value: i32) -> Option<i32> {
        let idx = self.texel_index(x, y)?;
        let slot = self.texels.get_mut(idx)?;
        let prev = *slot;
        *slot = prev.max(value);
        self.b_wrote_this_frame = true;
        Some(prev)
    }

    /// Populate direct 2D dispatch arguments `[width, height, 1]` on `context`.
    pub fn get_dispatch_args(&self, context: &mut FNDIGpuComputeDispatchArgsGenContext) {
        context.set_direct_2d(self.size, INDEX_NONE_U32);
    }

    /// Reset per-frame read/write tracking flags at post-simulate.
    pub fn post_simulate(&mut self) {
        self.b_wrote_this_frame = false;
        self.b_read_this_frame = false;
    }
}

/// Integer 2D render target data interface matching `UNiagaraDataInterfaceIntRenderTarget2D`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceIntRenderTarget2D {
    pub size: [i32; 2],
    pub b_preview_render_target: bool,
    pub preview_display_range: [f32; 2],
    pub user_parameter_name: String,
}

impl Default for UNiagaraDataInterfaceIntRenderTarget2D {
    /// Construct a default integer 2D render target data interface.
    fn default() -> Self {
        Self {
            size: [0, 0],
            b_preview_render_target: false,
            preview_display_range: [0.0, 255.0],
            user_parameter_name: String::new(),
        }
    }
}

impl UNiagaraDataInterfaceIntRenderTarget2D {
    /// Initialize per-instance storage using configured size and preview range.
    pub fn init_per_instance_data(&self) -> FNDIIntRenderTarget2DInstanceData {
        let mut inst = FNDIIntRenderTarget2DInstanceData {
            preview_display_range: self.preview_display_range,
            b_managed_texture: self.user_parameter_name.is_empty(),
            ..FNDIIntRenderTarget2DInstanceData::default()
        };
        if self.size[0] > 0 && self.size[1] > 0 {
            let _ = inst.set_size(self.size[0], self.size[1]);
        }
        inst
    }
}
