use crate::niagara_data_interface_render_target_2d_array::{
    ERenderTarget2DArrayFilter, ERenderTarget2DArrayFormat,
};
use crate::niagara_data_interface_rw::{FNDIGpuComputeDispatchArgsGenContext, INDEX_NONE_U32};

/// Number of faces in a cubemap render target (`+X, -X, +Y, -Y, +Z, -Z`).
pub const CUBE_FACE_COUNT: usize = 6;

/// Per-instance cubemap render-target state (`FRenderTargetCubeRWInstanceData`).
#[derive(Clone, Debug, PartialEq)]
pub struct FRenderTargetCubeRWInstanceData {
    pub size: i32,
    pub format: ERenderTarget2DArrayFormat,
    pub filter: ERenderTarget2DArrayFilter,
    pub b_managed_texture: bool,
    pub mip_levels: i32,
    pub b_wrote_this_frame: bool,
    pub b_read_this_frame: bool,
    pub b_needs_transition: bool,
    faces: [Vec<[f32; 4]>; CUBE_FACE_COUNT],
}

impl Default for FRenderTargetCubeRWInstanceData {
    /// Construct a default zero-sized cubemap render target instance.
    fn default() -> Self {
        Self {
            size: 0,
            format: ERenderTarget2DArrayFormat::RGBA16f,
            filter: ERenderTarget2DArrayFilter::Default,
            b_managed_texture: true,
            mip_levels: 1,
            b_wrote_this_frame: false,
            b_read_this_frame: false,
            b_needs_transition: false,
            faces: std::array::from_fn(|_| Vec::new()),
        }
    }
}

impl FRenderTargetCubeRWInstanceData {
    /// Resize all 6 cube faces to `size x size` and compute full mip count.
    pub fn set_size(&mut self, size: i32) -> bool {
        if size <= 0 {
            return false;
        }
        let face_texels = (size as usize).saturating_mul(size as usize);
        self.size = size;
        self.mip_levels = (32 - (size as u32).leading_zeros()) as i32;
        for face in &mut self.faces {
            face.clear();
            face.resize(face_texels, [0.0; 4]);
        }
        true
    }

    /// Return the edge resolution of each cubemap face.
    pub fn get_size(&self) -> i32 {
        self.size
    }

    /// Return the number of mip levels for the current face size.
    pub fn get_num_mip_levels(&self) -> i32 {
        self.mip_levels
    }

    /// Store an RGBA texel on `face` (`0..6`) at integer pixel `(x, y)`.
    pub fn store_face_texel(&mut self, face: usize, x: i32, y: i32, rgba: [f32; 4]) -> bool {
        if face >= CUBE_FACE_COUNT || x < 0 || y < 0 || x >= self.size || y >= self.size {
            return false;
        }
        let idx = (x as usize) + (y as usize) * (self.size as usize);
        if let Some(slot) = self.faces[face].get_mut(idx) {
            *slot = rgba;
            self.b_wrote_this_frame = true;
            self.b_needs_transition = true;
            return true;
        }
        false
    }

    /// Load a discrete RGBA texel from `face` (`0..6`) at `(x, y)`.
    pub fn load_face_texel(&mut self, face: usize, x: i32, y: i32) -> [f32; 4] {
        self.b_read_this_frame = true;
        if face >= CUBE_FACE_COUNT || x < 0 || y < 0 || x >= self.size || y >= self.size {
            return [0.0; 4];
        }
        let idx = (x as usize) + (y as usize) * (self.size as usize);
        self.faces[face].get(idx).copied().unwrap_or([0.0; 4])
    }

    /// Project a 3D direction vector onto `(face_index, u, v)` in `[0, 1]`.
    pub fn direction_to_face_uv(dir: [f32; 3]) -> (usize, f32, f32) {
        let ax = dir[0].abs();
        let ay = dir[1].abs();
        let az = dir[2].abs();
        let (face, sc, tc, ma) = if ax >= ay && ax >= az {
            if dir[0] >= 0.0 {
                (0, -dir[2], -dir[1], ax)
            } else {
                (1, dir[2], -dir[1], ax)
            }
        } else if ay >= ax && ay >= az {
            if dir[1] >= 0.0 {
                (2, dir[0], dir[2], ay)
            } else {
                (3, dir[0], -dir[2], ay)
            }
        } else if dir[2] >= 0.0 {
            (4, dir[0], -dir[1], az)
        } else {
            (5, -dir[0], -dir[1], az)
        };
        if ma <= 1e-8 {
            return (0, 0.5, 0.5);
        }
        let u = (0.5 * (sc / ma + 1.0)).clamp(0.0, 1.0);
        let v = (0.5 * (tc / ma + 1.0)).clamp(0.0, 1.0);
        (face, u, v)
    }

    /// Sample the cubemap along 3D direction `dir` with bilinear face filtering.
    pub fn sample_direction(&mut self, dir: [f32; 3]) -> [f32; 4] {
        self.b_read_this_frame = true;
        if self.size <= 0 {
            return [0.0; 4];
        }
        let (face, u, v) = Self::direction_to_face_uv(dir);
        let fx = u * (self.size as f32) - 0.5;
        let fy = v * (self.size as f32) - 0.5;
        let x0 = (fx.floor() as i32).clamp(0, self.size - 1);
        let y0 = (fy.floor() as i32).clamp(0, self.size - 1);
        let x1 = (x0 + 1).min(self.size - 1);
        let y1 = (y0 + 1).min(self.size - 1);
        let tx = (fx - fx.floor()).clamp(0.0, 1.0);
        let ty = (fy - fy.floor()).clamp(0.0, 1.0);

        let c00 = self.load_face_texel(face, x0, y0);
        let c10 = self.load_face_texel(face, x1, y0);
        let c01 = self.load_face_texel(face, x0, y1);
        let c11 = self.load_face_texel(face, x1, y1);
        let top = lerp4(c00, c10, tx);
        let bot = lerp4(c01, c11, tx);
        lerp4(top, bot, ty)
    }

    /// Populate direct 3D dispatch dimensions `(size, size, 6)` on `context`.
    pub fn get_dispatch_args(&self, context: &mut FNDIGpuComputeDispatchArgsGenContext) {
        context.set_direct(
            [self.size, self.size, CUBE_FACE_COUNT as i32],
            INDEX_NONE_U32,
        );
    }

    /// Reset per-frame access tracking flags at post-simulate.
    pub fn post_simulate(&mut self) {
        self.b_wrote_this_frame = false;
        self.b_read_this_frame = false;
        self.b_needs_transition = false;
    }
}

/// Cubemap render target data interface matching `UNiagaraDataInterfaceRenderTargetCube`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceRenderTargetCube {
    pub size: i32,
    pub override_format: ERenderTarget2DArrayFormat,
    pub override_filter: ERenderTarget2DArrayFilter,
    pub b_inherit_user_parameter_settings: bool,
    pub b_override_format: bool,
}

impl Default for UNiagaraDataInterfaceRenderTargetCube {
    /// Construct a default 128x128 RGBA16f cubemap render-target data interface.
    fn default() -> Self {
        Self {
            size: 128,
            override_format: ERenderTarget2DArrayFormat::RGBA16f,
            override_filter: ERenderTarget2DArrayFilter::Default,
            b_inherit_user_parameter_settings: false,
            b_override_format: false,
        }
    }
}

impl UNiagaraDataInterfaceRenderTargetCube {
    /// Initialize per-instance cubemap storage using configured size, format, and filter.
    pub fn init_per_instance_data(&self) -> FRenderTargetCubeRWInstanceData {
        let mut data = FRenderTargetCubeRWInstanceData {
            format: self.override_format,
            filter: self.override_filter,
            b_managed_texture: !self.b_inherit_user_parameter_settings,
            ..FRenderTargetCubeRWInstanceData::default()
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
