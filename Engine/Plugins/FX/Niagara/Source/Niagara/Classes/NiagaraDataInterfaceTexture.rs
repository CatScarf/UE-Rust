use crate::vector_vm::{FVMExternalFunction, FVMUserPtr, FVectorVMExternalFunctionContext};
use std::sync::{Arc, Mutex};

const DEFAULT_FALLBACK_RGBA: [f32; 4] = [1.0, 0.0, 1.0, 1.0];

/// CPU-sampled 2D texture resource with optional mip chain backing `UNiagaraDataInterfaceTexture`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraTextureResource {
    pub size: [i32; 2],
    pub mip_levels: Vec<Vec<[f32; 4]>>,
}

impl FNiagaraTextureResource {
    /// Allocate a constant-filled mip-0 texture of size `[width, height]`.
    pub fn new(width: i32, height: i32, fill: [f32; 4]) -> Self {
        let w = width.max(1) as usize;
        let h = height.max(1) as usize;
        Self {
            size: [w as i32, h as i32],
            mip_levels: vec![vec![fill; w * h]],
        }
    }

    /// Return the pixel dimensions for the requested mip level (`max(size >> mip, 1)`).
    pub fn mip_dimensions(&self, mip_level: i32) -> [f32; 2] {
        let shift = mip_level.clamp(0, 30) as u32;
        let w = (self.size[0] >> shift).max(1);
        let h = (self.size[1] >> shift).max(1);
        [w as f32, h as f32]
    }

    /// Read one texel with clamped coordinates from `mip_level`.
    pub fn load_texel(&self, x: i32, y: i32, mip_level: i32) -> [f32; 4] {
        let mip = self
            .mip_levels
            .get((mip_level.max(0) as usize).min(self.mip_levels.len().saturating_sub(1)));
        let Some(pixels) = mip else {
            return DEFAULT_FALLBACK_RGBA;
        };
        let [w_f, h_f] = self.mip_dimensions(mip_level);
        let w = w_f as usize;
        let h = h_f as usize;
        let cx = x.clamp(0, w.saturating_sub(1) as i32) as usize;
        let cy = y.clamp(0, h.saturating_sub(1) as i32) as usize;
        pixels
            .get(cy * w + cx)
            .copied()
            .unwrap_or(DEFAULT_FALLBACK_RGBA)
    }

    /// Sample normalized UV coordinates `(0..1)` with bilinear filtering at `mip_level`.
    pub fn sample_bilinear(&self, uv: [f32; 2], mip_level: i32) -> [f32; 4] {
        if self.mip_levels.is_empty() || self.size[0] <= 0 || self.size[1] <= 0 {
            return DEFAULT_FALLBACK_RGBA;
        }
        let [w_f, h_f] = self.mip_dimensions(mip_level);
        let fx = uv[0].clamp(0.0, 1.0) * (w_f - 1.0).max(0.0);
        let fy = uv[1].clamp(0.0, 1.0) * (h_f - 1.0).max(0.0);
        let x0 = fx.floor() as i32;
        let y0 = fy.floor() as i32;
        let tx = fx - fx.floor();
        let ty = fy - fy.floor();
        let c00 = self.load_texel(x0, y0, mip_level);
        let c10 = self.load_texel(x0 + 1, y0, mip_level);
        let c01 = self.load_texel(x0, y0 + 1, mip_level);
        let c11 = self.load_texel(x0 + 1, y0 + 1, mip_level);
        std::array::from_fn(|ch| {
            let top = c00[ch] + (c10[ch] - c00[ch]) * tx;
            let bot = c01[ch] + (c11[ch] - c01[ch]) * tx;
            top + (bot - top) * ty
        })
    }

    /// Sample a pseudo-volume flipbook grid packed into a 2D texture.
    pub fn sample_pseudo_volume(
        &self,
        uvw: [f32; 3],
        xy_num_frames: [f32; 2],
        total_num_frames: f32,
        mip_level: i32,
    ) -> [f32; 4] {
        let nx = xy_num_frames[0].max(1.0);
        let ny = xy_num_frames[1].max(1.0);
        let max_frame = (total_num_frames - 1.0).max(0.0);
        let z = uvw[2].clamp(0.0, 1.0) * max_frame;
        let frame0 = z.floor() as i32;
        let frame1 = (frame0 + 1).min(max_frame as i32);
        let frac = z - frame0 as f32;
        let cols = nx as i32;
        let sub_uv = |frame: i32| -> [f32; 2] {
            let cx = (frame % cols) as f32;
            let cy = (frame / cols) as f32;
            [
                (cx + uvw[0].clamp(0.0, 1.0)) / nx,
                (cy + uvw[1].clamp(0.0, 1.0)) / ny,
            ]
        };
        let a = self.sample_bilinear(sub_uv(frame0), mip_level);
        let b = self.sample_bilinear(sub_uv(frame1), mip_level);
        std::array::from_fn(|ch| a[ch] + (b[ch] - a[ch]) * frac)
    }
}

/// Game-thread per-instance texture state mirroring `FNDITextureInstanceData_GameThread`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNDITextureInstanceData {
    pub current_texture: Option<Arc<FNiagaraTextureResource>>,
    pub current_texture_size: [i32; 2],
    pub current_texture_mip_levels: i32,
    pub user_parameter_name: Option<String>,
}

/// Render-thread texture snapshot mirroring `FNDITextureInstanceData_RenderThread`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub struct FNDITextureInstanceData_RenderThread {
    pub texture_size: [i32; 2],
    pub mip_levels: i32,
    pub has_valid_resource: bool,
}

/// Niagara data interface allowing CPU and GPU texture sampling and dimension queries.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraDataInterfaceTexture {
    pub texture: Option<Arc<FNiagaraTextureResource>>,
    pub texture_user_parameter: Option<String>,
}

impl UNiagaraDataInterfaceTexture {
    pub const LOAD_TEXTURE_2D_NAME: &'static str = "LoadTexture2D";
    pub const GATHER_RED_TEXTURE_2D_NAME: &'static str = "GatherRedTexture2D";
    pub const SAMPLE_TEXTURE_2D_NAME: &'static str = "SampleTexture2D";
    pub const SAMPLE_PSEUDO_VOLUME_TEXTURE_NAME: &'static str = "SamplePseudoVolumeTexture";
    pub const GET_TEXTURE_DIMENSIONS_NAME: &'static str = "GetTextureDimensions";
    pub const GET_NUM_MIP_LEVELS_NAME: &'static str = "GetNumMipLevels";

    /// Construct an empty texture data interface.
    pub fn new() -> Self {
        Self::default()
    }

    /// Assign the underlying texture resource.
    pub fn set_texture(&mut self, texture: Option<Arc<FNiagaraTextureResource>>) {
        self.texture = texture;
    }

    /// Compare two texture data interfaces for equivalence.
    pub fn equals(&self, other: &Self) -> bool {
        self.texture == other.texture && self.texture_user_parameter == other.texture_user_parameter
    }

    /// Copy settings and texture reference into `destination`.
    pub fn copy_to(&self, destination: &mut Self) {
        destination.texture = self.texture.clone();
        destination.texture_user_parameter = self.texture_user_parameter.clone();
    }

    /// Initialize per-instance texture tracking data.
    pub fn init_per_instance_data(&self) -> FNDITextureInstanceData {
        let mut data = FNDITextureInstanceData {
            current_texture: self.texture.clone(),
            current_texture_size: [0, 0],
            current_texture_mip_levels: 0,
            user_parameter_name: self.texture_user_parameter.clone(),
        };
        self.sync_dimensions(&mut data);
        data
    }

    /// Synchronize texture dimensions and mip level count on tick.
    pub fn per_instance_tick(
        &self,
        instance_data: &mut FNDITextureInstanceData,
        override_texture: Option<&Arc<FNiagaraTextureResource>>,
    ) -> FNDITextureInstanceData_RenderThread {
        let chosen = override_texture.cloned().or_else(|| self.texture.clone());
        instance_data.current_texture = chosen;
        self.sync_dimensions(instance_data);
        FNDITextureInstanceData_RenderThread {
            texture_size: instance_data.current_texture_size,
            mip_levels: instance_data.current_texture_mip_levels,
            has_valid_resource: instance_data.current_texture.is_some(),
        }
    }

    /// Return the dimensions of the bound texture at `mip_level` (`max(size >> mip, 1)`).
    pub fn get_texture_dimensions(
        instance_data: &FNDITextureInstanceData,
        mip_level: i32,
    ) -> [f32; 2] {
        let shift = mip_level.clamp(0, 30) as u32;
        [
            (instance_data.current_texture_size[0] >> shift).max(1) as f32,
            (instance_data.current_texture_size[1] >> shift).max(1) as f32,
        ]
    }

    /// Return the number of mip levels of the bound texture.
    pub fn get_num_mip_levels(instance_data: &FNDITextureInstanceData) -> i32 {
        instance_data.current_texture_mip_levels
    }

    /// Bind a VectorVM external callback matching UE6 texture VM bindings.
    pub fn get_vm_external_function(
        function_name: &str,
        user_ptr_index: usize,
    ) -> Option<FVMExternalFunction> {
        if function_name == Self::SAMPLE_TEXTURE_2D_NAME {
            Some(Arc::new(move |ctx| vm_sample_texture(ctx, user_ptr_index)))
        } else if function_name == Self::SAMPLE_PSEUDO_VOLUME_TEXTURE_NAME {
            Some(Arc::new(move |ctx| {
                vm_sample_pseudo_volume_texture(ctx, user_ptr_index)
            }))
        } else if function_name == Self::GET_TEXTURE_DIMENSIONS_NAME {
            Some(Arc::new(move |ctx| {
                vm_get_texture_dimensions(ctx, user_ptr_index)
            }))
        } else if function_name == Self::GET_NUM_MIP_LEVELS_NAME {
            Some(Arc::new(move |ctx| {
                vm_get_num_mip_levels(ctx, user_ptr_index)
            }))
        } else {
            None
        }
    }

    /// Refresh cached size and mip count from `current_texture`.
    fn sync_dimensions(&self, instance_data: &mut FNDITextureInstanceData) {
        if let Some(tex) = &instance_data.current_texture {
            instance_data.current_texture_size = tex.size;
            instance_data.current_texture_mip_levels = tex.mip_levels.len().max(1) as i32;
        } else {
            instance_data.current_texture_size = [0, 0];
            instance_data.current_texture_mip_levels = 0;
        }
    }
}

/// Execute `SampleTexture2D` in VectorVM (`InUV.xy, InMipLevel -> OutRGBA`).
fn vm_sample_texture(context: &mut FVectorVMExternalFunctionContext, user_ptr_index: usize) {
    let in_u = context.get_next_register();
    let in_v = context.get_next_register();
    let in_mip = context.get_next_register();
    let out = [
        context.get_next_register(),
        context.get_next_register(),
        context.get_next_register(),
        context.get_next_register(),
    ];
    let texture = context.get_user_ptr_table(user_ptr_index).and_then(|ptr| {
        let guard = ptr.lock().unwrap_or_else(|p| p.into_inner());
        guard
            .downcast_ref::<FNDITextureInstanceData>()
            .and_then(|d| d.current_texture.clone())
    });
    for i in 0..context.get_num_instances() {
        let rgba = match &texture {
            Some(tex) => tex.sample_bilinear(
                [in_u.get_f32(i), in_v.get_f32(i)],
                in_mip.get_f32(i).round() as i32,
            ),
            None => DEFAULT_FALLBACK_RGBA,
        };
        for (reg, value) in out.iter().zip(rgba) {
            reg.set_f32(i, value);
        }
    }
}

/// Execute `SamplePseudoVolumeTexture` in VectorVM (`13` inputs -> `4` float outputs).
fn vm_sample_pseudo_volume_texture(
    context: &mut FVectorVMExternalFunctionContext,
    user_ptr_index: usize,
) {
    let in_u = context.get_next_register();
    let in_v = context.get_next_register();
    let in_w = context.get_next_register();
    let in_nx = context.get_next_register();
    let in_ny = context.get_next_register();
    let in_total = context.get_next_register();
    let _in_mip_mode = context.get_next_register();
    let in_mip = context.get_next_register();
    let _in_ddx_x = context.get_next_register();
    let _in_ddx_y = context.get_next_register();
    let _in_ddy_x = context.get_next_register();
    let _in_ddy_y = context.get_next_register();
    let out = [
        context.get_next_register(),
        context.get_next_register(),
        context.get_next_register(),
        context.get_next_register(),
    ];
    let texture = context.get_user_ptr_table(user_ptr_index).and_then(|ptr| {
        let guard = ptr.lock().unwrap_or_else(|p| p.into_inner());
        guard
            .downcast_ref::<FNDITextureInstanceData>()
            .and_then(|d| d.current_texture.clone())
    });
    for i in 0..context.get_num_instances() {
        let rgba = match &texture {
            Some(tex) => tex.sample_pseudo_volume(
                [in_u.get_f32(i), in_v.get_f32(i), in_w.get_f32(i)],
                [in_nx.get_f32(i), in_ny.get_f32(i)],
                in_total.get_f32(i),
                in_mip.get_f32(i).round() as i32,
            ),
            None => DEFAULT_FALLBACK_RGBA,
        };
        for (reg, value) in out.iter().zip(rgba) {
            reg.set_f32(i, value);
        }
    }
}

/// Execute `GetTextureDimensions` in VectorVM (`InMipLevel -> Width, Height`).
fn vm_get_texture_dimensions(
    context: &mut FVectorVMExternalFunctionContext,
    user_ptr_index: usize,
) {
    let in_mip = context.get_next_register();
    let out_w = context.get_next_register();
    let out_h = context.get_next_register();
    let Some(ptr) = context.get_user_ptr_table(user_ptr_index) else {
        return;
    };
    let guard = ptr.lock().unwrap_or_else(|p| p.into_inner());
    let Some(data) = guard.downcast_ref::<FNDITextureInstanceData>() else {
        return;
    };
    for i in 0..context.get_num_instances() {
        let dims =
            UNiagaraDataInterfaceTexture::get_texture_dimensions(data, in_mip.get_u32(i) as i32);
        out_w.set_f32(i, dims[0]);
        out_h.set_f32(i, dims[1]);
    }
}

/// Execute `GetNumMipLevels` in VectorVM (`-> NumMipLevels`).
fn vm_get_num_mip_levels(context: &mut FVectorVMExternalFunctionContext, user_ptr_index: usize) {
    let out_mips = context.get_next_register();
    let Some(ptr) = context.get_user_ptr_table(user_ptr_index) else {
        return;
    };
    let guard = ptr.lock().unwrap_or_else(|p| p.into_inner());
    let Some(data) = guard.downcast_ref::<FNDITextureInstanceData>() else {
        return;
    };
    let mips = UNiagaraDataInterfaceTexture::get_num_mip_levels(data) as u32;
    for i in 0..context.get_num_instances() {
        out_mips.set_u32(i, mips);
    }
}

/// Wrap `FNDITextureInstanceData` in a VM user pointer handle.
pub fn make_texture_user_ptr(data: FNDITextureInstanceData) -> FVMUserPtr {
    Arc::new(Mutex::new(data))
}
