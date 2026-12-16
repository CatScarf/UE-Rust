use crate::vector_vm::{FVMExternalFunction, FVMUserPtr, FVectorVMExternalFunctionContext};
use std::sync::{Arc, Mutex};

const MAX_TEXTURE_DIMENSIONS: i32 = 16384;
const NIAGARA_TRUE: u32 = u32::MAX;
const NIAGARA_FALSE: u32 = 0;

/// Controls when mipmaps are rebuilt for render targets written by Niagara.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraMipMapGeneration {
    #[default]
    Disabled = 0,
    PostStage = 1,
    PostSimulate = 2,
}

/// Filter mode used when downsampling Niagara render target mip levels.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraMipMapGenerationType {
    #[default]
    Unfiltered = 0,
    Linear = 1,
    Blur1 = 2,
    Blur2 = 3,
    Blur3 = 4,
    Blur4 = 5,
}

/// Render target pixel format mirroring UE `ETextureRenderTargetFormat`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ETextureRenderTargetFormat {
    R8 = 0,
    RG8 = 1,
    RGBA8 = 2,
    Rgba8Srgb = 3,
    R16f = 4,
    RG16f = 5,
    #[default]
    RGBA16f = 6,
    R32f = 7,
    RG32f = 8,
    RGBA32f = 9,
    RGB10A2 = 10,
}

/// Whether `format` supports typed UAV stores in compute shaders.
pub fn format_supports_typed_uav_store(format: ETextureRenderTargetFormat) -> bool {
    matches!(
        format,
        ETextureRenderTargetFormat::R32f
            | ETextureRenderTargetFormat::RGBA16f
            | ETextureRenderTargetFormat::RGBA32f
            | ETextureRenderTargetFormat::R16f
            | ETextureRenderTargetFormat::RG16f
            | ETextureRenderTargetFormat::RG32f
    )
}

/// Select a UAV-capable render target format following UE6 `NiagaraDataInterfaceRenderTargetCommon`.
pub fn get_render_target_format(
    b_override_format: bool,
    override_format: ETextureRenderTargetFormat,
    default_format: ETextureRenderTargetFormat,
) -> Option<ETextureRenderTargetFormat> {
    let mut format = if b_override_format {
        override_format
    } else {
        default_format
    };
    while !format_supports_typed_uav_store(format) {
        let next = match format {
            ETextureRenderTargetFormat::R8 => ETextureRenderTargetFormat::R16f,
            ETextureRenderTargetFormat::RG8 => ETextureRenderTargetFormat::RG16f,
            ETextureRenderTargetFormat::RGBA8 | ETextureRenderTargetFormat::Rgba8Srgb => {
                ETextureRenderTargetFormat::RGBA16f
            }
            ETextureRenderTargetFormat::R16f => ETextureRenderTargetFormat::R32f,
            ETextureRenderTargetFormat::RG16f => ETextureRenderTargetFormat::RG32f,
            ETextureRenderTargetFormat::RGBA16f
            | ETextureRenderTargetFormat::R32f
            | ETextureRenderTargetFormat::RG32f
            | ETextureRenderTargetFormat::RGBA32f
            | ETextureRenderTargetFormat::RGB10A2 => ETextureRenderTargetFormat::RGBA32f,
        };
        if next == format {
            return None;
        }
        format = next;
    }
    Some(format)
}

/// Per-instance game-thread and CPU pixel state for `UNiagaraDataInterfaceRenderTarget2D`.
#[derive(Clone, Debug, PartialEq)]
pub struct FRenderTarget2DRWInstanceData {
    pub b_release_resources: bool,
    pub size: [i32; 2],
    pub format: ETextureRenderTargetFormat,
    pub mip_map_generation: ENiagaraMipMapGeneration,
    pub mip_map_generation_type: ENiagaraMipMapGenerationType,
    pub b_managed_texture: bool,
    pub b_rebuild_mips: bool,
    pub b_read_this_frame: bool,
    pub b_wrote_this_frame: bool,
    pub mip_pixels: Vec<Vec<[f32; 4]>>,
}

impl Default for FRenderTarget2DRWInstanceData {
    /// Construct unallocated instance data matching UE defaults.
    fn default() -> Self {
        Self {
            b_release_resources: false,
            size: [0, 0],
            format: ETextureRenderTargetFormat::RGBA16f,
            mip_map_generation: ENiagaraMipMapGeneration::Disabled,
            mip_map_generation_type: ENiagaraMipMapGenerationType::Linear,
            b_managed_texture: false,
            b_rebuild_mips: false,
            b_read_this_frame: false,
            b_wrote_this_frame: false,
            mip_pixels: Vec::new(),
        }
    }
}

impl FRenderTarget2DRWInstanceData {
    /// Allocate or resize backing CPU texel buffers when texture size or release state changes.
    pub fn ensure_allocated(&mut self) {
        if self.b_release_resources || self.size[0] <= 0 || self.size[1] <= 0 {
            self.mip_pixels.clear();
            self.b_managed_texture = false;
            return;
        }
        let w = self.size[0] as usize;
        let h = self.size[1] as usize;
        let expected_mip0 = w * h;
        if self
            .mip_pixels
            .first()
            .is_none_or(|m| m.len() != expected_mip0)
        {
            self.mip_pixels.clear();
            self.mip_pixels.push(vec![[0.0; 4]; expected_mip0]);
            self.b_managed_texture = true;
            self.b_rebuild_mips = true;
        }
    }

    /// Return the total number of mip levels implied by `size` and `mip_map_generation`.
    pub fn get_num_mip_levels(&self) -> i32 {
        if self.mip_map_generation == ENiagaraMipMapGeneration::Disabled {
            1
        } else {
            let max_dim = self.size[0].max(self.size[1]).max(1) as u32;
            max_dim.ilog2() as i32 + 1
        }
    }

    /// Downsample mip `0` into lower mip levels using 2x2 box averaging.
    pub fn rebuild_mips(&mut self) {
        if self.mip_pixels.is_empty() || self.size[0] <= 0 || self.size[1] <= 0 {
            self.b_rebuild_mips = false;
            return;
        }
        let target_mips = self.get_num_mip_levels() as usize;
        self.mip_pixels.truncate(1);
        let mut prev_w = self.size[0] as usize;
        let mut prev_h = self.size[1] as usize;
        for _ in 1..target_mips {
            let next_w = (prev_w / 2).max(1);
            let next_h = (prev_h / 2).max(1);
            let Some(prev) = self.mip_pixels.last() else {
                break;
            };
            let mut next = vec![[0.0f32; 4]; next_w * next_h];
            for y in 0..next_h {
                for x in 0..next_w {
                    let sx0 = (x * 2).min(prev_w - 1);
                    let sx1 = (sx0 + 1).min(prev_w - 1);
                    let sy0 = (y * 2).min(prev_h - 1);
                    let sy1 = (sy0 + 1).min(prev_h - 1);
                    let samples = [
                        prev[sy0 * prev_w + sx0],
                        prev[sy0 * prev_w + sx1],
                        prev[sy1 * prev_w + sx0],
                        prev[sy1 * prev_w + sx1],
                    ];
                    next[y * next_w + x] = std::array::from_fn(|ch| {
                        0.25 * (samples[0][ch] + samples[1][ch] + samples[2][ch] + samples[3][ch])
                    });
                }
            }
            self.mip_pixels.push(next);
            prev_w = next_w;
            prev_h = next_h;
        }
        self.b_rebuild_mips = false;
    }

    /// Write an RGBA value at `(index_x, index_y)` in mip `0` when enabled.
    pub fn set_render_target_value(
        &mut self,
        enabled: bool,
        index_x: i32,
        index_y: i32,
        value: [f32; 4],
    ) {
        if !enabled
            || index_x < 0
            || index_y < 0
            || index_x >= self.size[0]
            || index_y >= self.size[1]
        {
            return;
        }
        self.ensure_allocated();
        if let Some(mip0) = self.mip_pixels.get_mut(0) {
            let idx = index_y as usize * self.size[0] as usize + index_x as usize;
            if let Some(slot) = mip0.get_mut(idx) {
                *slot = value;
                self.b_wrote_this_frame = true;
                self.b_rebuild_mips = self.mip_map_generation != ENiagaraMipMapGeneration::Disabled;
            }
        }
    }

    /// Load an RGBA texel at `(index_x, index_y, mip_level)`, returning zero if out of bounds.
    pub fn load_render_target_value(
        &mut self,
        index_x: i32,
        index_y: i32,
        mip_level: i32,
    ) -> [f32; 4] {
        self.b_read_this_frame = true;
        let mip_idx = mip_level.max(0) as usize;
        let Some(pixels) = self.mip_pixels.get(mip_idx) else {
            return [0.0; 4];
        };
        let w = (self.size[0] >> mip_level.clamp(0, 30)).max(1);
        let h = (self.size[1] >> mip_level.clamp(0, 30)).max(1);
        if index_x < 0 || index_y < 0 || index_x >= w || index_y >= h {
            return [0.0; 4];
        }
        pixels
            .get(index_y as usize * w as usize + index_x as usize)
            .copied()
            .unwrap_or([0.0; 4])
    }
}

/// Niagara data interface providing GPU-style 2D render target resources and VM sizing helpers.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceRenderTarget2D {
    pub size: [i32; 2],
    pub mip_map_generation: ENiagaraMipMapGeneration,
    pub mip_map_generation_type: ENiagaraMipMapGenerationType,
    pub override_render_target_format: ETextureRenderTargetFormat,
    pub b_inherit_user_parameter_settings: bool,
    pub b_override_format: bool,
    pub resolution_multiplier: f32,
}

impl Default for UNiagaraDataInterfaceRenderTarget2D {
    /// Construct a render target data interface with `256x256` RGBA16f defaults.
    fn default() -> Self {
        Self {
            size: [256, 256],
            mip_map_generation: ENiagaraMipMapGeneration::Disabled,
            mip_map_generation_type: ENiagaraMipMapGenerationType::Linear,
            override_render_target_format: ETextureRenderTargetFormat::RGBA16f,
            b_inherit_user_parameter_settings: false,
            b_override_format: false,
            resolution_multiplier: 1.0,
        }
    }
}

impl UNiagaraDataInterfaceRenderTarget2D {
    pub const SET_VALUE_NAME: &'static str = "SetRenderTargetValue";
    pub const LOAD_VALUE_NAME: &'static str = "LoadRenderTargetValue";
    pub const SAMPLE_VALUE_NAME: &'static str = "SampleRenderTargetValue";
    pub const SET_SIZE_NAME: &'static str = "SetRenderTargetSize";
    pub const GET_SIZE_NAME: &'static str = "GetRenderTargetSize";
    pub const RELEASE_RESOURCES_NAME: &'static str = "ReleaseResources";
    pub const GET_NUM_MIP_LEVELS_NAME: &'static str = "GetNumMipLevels";
    pub const SET_FORMAT_NAME: &'static str = "SetRenderTargetFormat";
    pub const LINEAR_TO_INDEX_NAME: &'static str = "LinearToIndex";
    pub const EXEC_TO_INDEX_NAME: &'static str = "ExecToIndex";
    pub const EXEC_TO_UNIT_NAME: &'static str = "ExecToUnit";

    /// Construct a render target data interface with default dimensions and format.
    pub fn new() -> Self {
        Self::default()
    }

    /// Convert a linear texel index into 2D `(x, y)` texel coordinates.
    pub fn linear_to_index(&self, linear: i32) -> [i32; 2] {
        let w = self.size[0].max(1);
        [linear.rem_euclid(w), linear.div_euclid(w)]
    }

    /// Initialize per-instance render target settings, applying resolution scaling and UAV fallback.
    pub fn init_per_instance_data(&self) -> Result<FRenderTarget2DRWInstanceData, String> {
        let format = get_render_target_format(
            self.b_override_format,
            self.override_render_target_format,
            ETextureRenderTargetFormat::RGBA16f,
        )
        .ok_or_else(|| "Failed to find a UAV-capable render target format".to_string())?;
        let mult = self.resolution_multiplier.max(0.01);
        let sx = ((self.size[0] as f32 * mult) as i32).clamp(1, MAX_TEXTURE_DIMENSIONS);
        let sy = ((self.size[1] as f32 * mult) as i32).clamp(1, MAX_TEXTURE_DIMENSIONS);
        Ok(FRenderTarget2DRWInstanceData {
            size: [sx, sy],
            format,
            mip_map_generation: self.mip_map_generation,
            mip_map_generation_type: self.mip_map_generation_type,
            ..FRenderTarget2DRWInstanceData::default()
        })
    }

    /// Execute pre-simulate render target setup, optionally inheriting user target dimensions.
    pub fn per_instance_tick(
        &self,
        instance_data: &mut FRenderTarget2DRWInstanceData,
        inherited_target: Option<([i32; 2], ETextureRenderTargetFormat, bool)>,
    ) -> bool {
        if instance_data.b_release_resources {
            return false;
        }
        if self.b_inherit_user_parameter_settings
            && let Some(([w, h], format, auto_mips)) = inherited_target
        {
            instance_data.size = [
                w.clamp(1, MAX_TEXTURE_DIMENSIONS),
                h.clamp(1, MAX_TEXTURE_DIMENSIONS),
            ];
            instance_data.format = format;
            if auto_mips {
                instance_data.mip_map_generation =
                    if self.mip_map_generation == ENiagaraMipMapGeneration::Disabled {
                        ENiagaraMipMapGeneration::PostStage
                    } else {
                        self.mip_map_generation
                    };
                instance_data.mip_map_generation_type = self.mip_map_generation_type;
            } else {
                instance_data.mip_map_generation = ENiagaraMipMapGeneration::Disabled;
                instance_data.mip_map_generation_type = ENiagaraMipMapGenerationType::Unfiltered;
            }
        }
        false
    }

    /// Execute post-simulate resource allocation/release and automatic mipmap rebuild.
    pub fn per_instance_tick_post_simulate(
        &self,
        instance_data: &mut FRenderTarget2DRWInstanceData,
    ) -> bool {
        instance_data.ensure_allocated();
        if instance_data.b_rebuild_mips
            && instance_data.mip_map_generation == ENiagaraMipMapGeneration::PostSimulate
        {
            instance_data.rebuild_mips();
        }
        instance_data.b_read_this_frame = false;
        instance_data.b_wrote_this_frame = false;
        false
    }

    /// Bind a VectorVM external callback matching UE6 `UNiagaraDataInterfaceRenderTarget2D`.
    pub fn get_vm_external_function(
        function_name: &str,
        user_ptr_index: usize,
        resolution_multiplier: f32,
    ) -> Option<FVMExternalFunction> {
        if function_name == Self::GET_SIZE_NAME {
            Some(Arc::new(move |ctx| vm_get_size(ctx, user_ptr_index)))
        } else if function_name == Self::SET_SIZE_NAME {
            Some(Arc::new(move |ctx| {
                vm_set_size(ctx, user_ptr_index, resolution_multiplier)
            }))
        } else if function_name == Self::RELEASE_RESOURCES_NAME {
            Some(Arc::new(move |ctx| {
                vm_release_resources(ctx, user_ptr_index)
            }))
        } else if function_name == Self::GET_NUM_MIP_LEVELS_NAME {
            Some(Arc::new(move |ctx| {
                vm_get_num_mip_levels(ctx, user_ptr_index)
            }))
        } else if function_name == Self::SET_FORMAT_NAME {
            Some(Arc::new(move |ctx| vm_set_format(ctx, user_ptr_index)))
        } else {
            None
        }
    }
}

/// Execute `GetRenderTargetSize` in VectorVM (`-> Width, Height`).
fn vm_get_size(context: &mut FVectorVMExternalFunctionContext, user_ptr_index: usize) {
    let out_w = context.get_next_register();
    let out_h = context.get_next_register();
    let Some(ptr) = context.get_user_ptr_table(user_ptr_index) else {
        return;
    };
    let guard = ptr.lock().unwrap_or_else(|p| p.into_inner());
    let Some(data) = guard.downcast_ref::<FRenderTarget2DRWInstanceData>() else {
        return;
    };
    for i in 0..context.get_num_instances() {
        out_w.set_u32(i, data.size[0] as u32);
        out_h.set_u32(i, data.size[1] as u32);
    }
}

/// Execute `SetRenderTargetSize` in VectorVM (`Width, Height, Execute -> Success`).
fn vm_set_size(
    context: &mut FVectorVMExternalFunctionContext,
    user_ptr_index: usize,
    resolution_multiplier: f32,
) {
    let in_w = context.get_next_register();
    let in_h = context.get_next_register();
    let in_exec = context.get_next_register();
    let out_ok = context.get_next_register();
    let Some(ptr) = context.get_user_ptr_table(user_ptr_index) else {
        return;
    };
    let mut guard = ptr.lock().unwrap_or_else(|p| p.into_inner());
    let Some(data) = guard.downcast_mut::<FRenderTarget2DRWInstanceData>() else {
        return;
    };
    let num_instances = context.get_num_instances();
    for i in 0..num_instances {
        let sx = in_w.get_u32(i) as i32;
        let sy = in_h.get_u32(i) as i32;
        let exec = in_exec.get_u32(i) != NIAGARA_FALSE;
        let success = num_instances == 1 && sx >= 0 && sy >= 0 && exec;
        out_ok.set_u32(i, if success { NIAGARA_TRUE } else { NIAGARA_FALSE });
        if success {
            data.b_release_resources = false;
            data.size = [
                ((sx as f32 * resolution_multiplier) as i32).clamp(1, MAX_TEXTURE_DIMENSIONS),
                ((sy as f32 * resolution_multiplier) as i32).clamp(1, MAX_TEXTURE_DIMENSIONS),
            ];
        }
    }
}

/// Execute `ReleaseResources` in VectorVM (`Execute`).
fn vm_release_resources(context: &mut FVectorVMExternalFunctionContext, user_ptr_index: usize) {
    let in_exec = context.get_next_register();
    let Some(ptr) = context.get_user_ptr_table(user_ptr_index) else {
        return;
    };
    let mut guard = ptr.lock().unwrap_or_else(|p| p.into_inner());
    let Some(data) = guard.downcast_mut::<FRenderTarget2DRWInstanceData>() else {
        return;
    };
    for i in 0..context.get_num_instances() {
        if in_exec.get_u32(i) != NIAGARA_FALSE {
            data.b_release_resources = true;
            data.size = [1, 1];
        }
    }
}

/// Execute `GetNumMipLevels` in VectorVM (`-> MipLevels`).
fn vm_get_num_mip_levels(context: &mut FVectorVMExternalFunctionContext, user_ptr_index: usize) {
    let out_mips = context.get_next_register();
    let Some(ptr) = context.get_user_ptr_table(user_ptr_index) else {
        return;
    };
    let guard = ptr.lock().unwrap_or_else(|p| p.into_inner());
    let Some(data) = guard.downcast_ref::<FRenderTarget2DRWInstanceData>() else {
        return;
    };
    let mips = data.get_num_mip_levels() as u32;
    for i in 0..context.get_num_instances() {
        out_mips.set_u32(i, mips);
    }
}

/// Execute `SetRenderTargetFormat` in VectorVM (`Format -> Success`).
fn vm_set_format(context: &mut FVectorVMExternalFunctionContext, user_ptr_index: usize) {
    let in_fmt = context.get_next_register();
    let out_ok = context.get_next_register();
    let Some(ptr) = context.get_user_ptr_table(user_ptr_index) else {
        return;
    };
    let mut guard = ptr.lock().unwrap_or_else(|p| p.into_inner());
    let Some(data) = guard.downcast_mut::<FRenderTarget2DRWInstanceData>() else {
        return;
    };
    let num_instances = context.get_num_instances();
    for i in 0..num_instances {
        let success = num_instances == 1;
        out_ok.set_u32(i, if success { NIAGARA_TRUE } else { NIAGARA_FALSE });
        if success {
            data.format = match in_fmt.get_u32(i) {
                0 => ETextureRenderTargetFormat::R8,
                1 => ETextureRenderTargetFormat::RG8,
                2 => ETextureRenderTargetFormat::RGBA8,
                3 => ETextureRenderTargetFormat::Rgba8Srgb,
                4 => ETextureRenderTargetFormat::R16f,
                5 => ETextureRenderTargetFormat::RG16f,
                7 => ETextureRenderTargetFormat::R32f,
                8 => ETextureRenderTargetFormat::RG32f,
                9 => ETextureRenderTargetFormat::RGBA32f,
                10 => ETextureRenderTargetFormat::RGB10A2,
                _ => ETextureRenderTargetFormat::RGBA16f,
            };
        }
    }
}

/// Wrap `FRenderTarget2DRWInstanceData` in a VM user pointer handle.
pub fn make_render_target_2d_user_ptr(data: FRenderTarget2DRWInstanceData) -> FVMUserPtr {
    Arc::new(Mutex::new(data))
}
