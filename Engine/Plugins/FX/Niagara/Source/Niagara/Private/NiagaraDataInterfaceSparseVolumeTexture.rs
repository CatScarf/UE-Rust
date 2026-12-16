use hashbrown::HashMap;

/// Single Sparse Volume Texture frame holding mip-0 attributes A and B.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FSparseVolumeTextureFrameData {
    pub resolution: [i32; 3],
    pub mip_levels: i32,
    pub packed_uniforms_0: [u32; 4],
    pub packed_uniforms_1: [u32; 4],
    pub attributes_a: Vec<[f32; 4]>,
    pub attributes_b: Vec<[f32; 4]>,
}

impl FSparseVolumeTextureFrameData {
    /// Return dimensions of `mip_level`, clamped to at least 1 per axis matching UE shift semantics.
    pub fn mip_dimensions(&self, mip_level: i32) -> [i32; 3] {
        let shift = mip_level.clamp(0, 30) as u32;
        [
            (self.resolution[0] >> shift).max(1),
            (self.resolution[1] >> shift).max(1),
            (self.resolution[2] >> shift).max(1),
        ]
    }

    /// Load unfiltered attributes `(A, B)` at voxel coordinates `(x, y, z)` and `mip_level`.
    pub fn load_voxel(&self, x: i32, y: i32, z: i32, mip_level: i32) -> ([f32; 4], [f32; 4]) {
        if self.resolution[0] <= 0 || self.resolution[1] <= 0 || self.resolution[2] <= 0 {
            return ([0.0; 4], [0.0; 4]);
        }
        let shift = mip_level.clamp(0, 30) as u32;
        let sx = (x << shift).clamp(0, self.resolution[0] - 1) as usize;
        let sy = (y << shift).clamp(0, self.resolution[1] - 1) as usize;
        let sz = (z << shift).clamp(0, self.resolution[2] - 1) as usize;
        let rx = self.resolution[0] as usize;
        let ry = self.resolution[1] as usize;
        let idx = (sz * ry + sy) * rx + sx;
        let a = self.attributes_a.get(idx).copied().unwrap_or([0.0; 4]);
        let b = self.attributes_b.get(idx).copied().unwrap_or([0.0; 4]);
        (a, b)
    }

    /// Trilinearly sample attributes `(A, B)` at clamped UVW `[0, 1]^3`.
    pub fn sample_uvw(&self, uvw: [f32; 3]) -> ([f32; 4], [f32; 4]) {
        if self.resolution[0] <= 0 || self.resolution[1] <= 0 || self.resolution[2] <= 0 {
            return ([0.0; 4], [0.0; 4]);
        }
        let dims = [
            self.resolution[0] as f32,
            self.resolution[1] as f32,
            self.resolution[2] as f32,
        ];
        let fx = (uvw[0].clamp(0.0, 1.0) * dims[0] - 0.5).clamp(0.0, dims[0] - 1.0);
        let fy = (uvw[1].clamp(0.0, 1.0) * dims[1] - 0.5).clamp(0.0, dims[1] - 1.0);
        let fz = (uvw[2].clamp(0.0, 1.0) * dims[2] - 0.5).clamp(0.0, dims[2] - 1.0);
        let x0 = fx.floor() as i32;
        let y0 = fy.floor() as i32;
        let z0 = fz.floor() as i32;
        let x1 = (x0 + 1).min(self.resolution[0] - 1);
        let y1 = (y0 + 1).min(self.resolution[1] - 1);
        let z1 = (z0 + 1).min(self.resolution[2] - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let tz = fz - z0 as f32;

        let mut out_a = [0.0f32; 4];
        let mut out_b = [0.0f32; 4];
        for (kz, wz) in [(z0, 1.0 - tz), (z1, tz)] {
            for (ky, wy) in [(y0, 1.0 - ty), (y1, ty)] {
                for (kx, wx) in [(x0, 1.0 - tx), (x1, tx)] {
                    let w = wx * wy * wz;
                    let (va, vb) = self.load_voxel(kx, ky, kz, 0);
                    for c in 0..4 {
                        out_a[c] += va[c] * w;
                        out_b[c] += vb[c] * w;
                    }
                }
            }
        }
        (out_a, out_b)
    }
}

/// Animated or static Sparse Volume Texture asset matching `USparseVolumeTexture`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FSparseVolumeTextureAsset {
    pub frames: Vec<FSparseVolumeTextureFrameData>,
}

impl FSparseVolumeTextureAsset {
    /// Return total number of animation frames in this asset.
    pub fn get_num_frames(&self) -> i32 {
        self.frames.len() as i32
    }

    /// Resolve a floating-point frame index into a clamped frame slot.
    pub fn frame_at(&self, frame_index: f32) -> Option<(usize, &FSparseVolumeTextureFrameData)> {
        if self.frames.is_empty() {
            return None;
        }
        let max_idx = (self.frames.len() - 1) as i32;
        let idx = (frame_index.floor() as i32).clamp(0, max_idx) as usize;
        Some((idx, &self.frames[idx]))
    }
}

/// Shader parameters matching `UNiagaraDataInterfaceSparseVolumeTexture::FShaderParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNDISparseVolumeTextureShaderParameters {
    pub packed_uniforms_0: [u32; 4],
    pub packed_uniforms_1: [u32; 4],
    pub texture_size: [i32; 3],
    pub mip_levels: i32,
    pub num_frames: i32,
}

/// Game-thread per-instance SVT state matching `FNDISparseVolumeTextureInstanceData_GameThread`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNDISparseVolumeTextureInstanceDataGT {
    pub current_frame_slot: Option<usize>,
    pub current_texture_size: [i32; 3],
    pub current_texture_mip_levels: i32,
    pub current_frame: f32,
    pub frame_rate: f32,
    pub num_frames: i32,
}

impl Default for FNDISparseVolumeTextureInstanceDataGT {
    /// Construct with UE default `frame_rate = 30.0`.
    fn default() -> Self {
        Self {
            current_frame_slot: None,
            current_texture_size: [0; 3],
            current_texture_mip_levels: 0,
            current_frame: 0.0,
            frame_rate: 30.0,
            num_frames: 0,
        }
    }
}

/// Render-thread per-instance SVT state matching `FNDISparseVolumeTextureInstanceData_RenderThread`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNDISparseVolumeTextureInstanceDataRT {
    pub frame: Option<FSparseVolumeTextureFrameData>,
    pub texture_size: [i32; 3],
    pub mip_levels: i32,
    pub num_frames: i32,
    pub rt_update_count: u32,
}

/// Render-thread proxy matching `FNiagaraDataInterfaceProxySparseVolumeTexture`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataInterfaceProxySparseVolumeTexture {
    pub instance_data_rt: HashMap<u64, FNDISparseVolumeTextureInstanceDataRT>,
}

/// Sparse Volume Texture sampling data interface matching `UNiagaraDataInterfaceSparseVolumeTexture`.
#[derive(Clone, Debug)]
pub struct UNiagaraDataInterfaceSparseVolumeTexture {
    pub sparse_volume_texture: Option<FSparseVolumeTextureAsset>,
    pub sparse_volume_texture_user_parameter: String,
    pub blocking_streaming_requests: bool,
    pub instance_data_gt: HashMap<u64, FNDISparseVolumeTextureInstanceDataGT>,
    pub proxy: FNiagaraDataInterfaceProxySparseVolumeTexture,
}

impl Default for UNiagaraDataInterfaceSparseVolumeTexture {
    /// Construct with UE default `blocking_streaming_requests = true`.
    fn default() -> Self {
        Self {
            sparse_volume_texture: None,
            sparse_volume_texture_user_parameter: String::new(),
            blocking_streaming_requests: true,
            instance_data_gt: HashMap::new(),
            proxy: FNiagaraDataInterfaceProxySparseVolumeTexture::default(),
        }
    }
}

impl UNiagaraDataInterfaceSparseVolumeTexture {
    /// Supported GPU HLSL function names matching `GetFunctionHLSL`.
    pub const GPU_FUNCTIONS: [&'static str; 5] = [
        "LoadSparseVolumeTexture",
        "SampleSparseVolumeTexture",
        "GetSparseVolumeTextureDimensions",
        "GetSparseVolumeTextureNumMipLevels",
        "GetSparseVolumeTextureNumFrames",
    ];

    /// Return true only for GPU compute simulation targets matching `CanExecuteOnTarget`.
    pub fn can_execute_on_target(&self, is_gpu_compute_sim: bool) -> bool {
        is_gpu_compute_sim
    }

    /// Return true when `function_name` is a supported GPU function.
    pub fn supports_gpu_function(function_name: &str) -> bool {
        Self::GPU_FUNCTIONS.contains(&function_name)
    }

    /// Assign the default Sparse Volume Texture asset matching `SetTexture`.
    pub fn set_texture(&mut self, asset: Option<FSparseVolumeTextureAsset>) {
        self.sparse_volume_texture = asset;
    }

    /// Initialize per-instance game-thread state matching `InitPerInstanceData`.
    pub fn init_per_instance_data(&mut self, system_instance_id: u64) -> bool {
        self.instance_data_gt.insert(
            system_instance_id,
            FNDISparseVolumeTextureInstanceDataGT::default(),
        );
        true
    }

    /// Destroy game-thread and render-thread per-instance state matching `DestroyPerInstanceData`.
    pub fn destroy_per_instance_data(&mut self, system_instance_id: u64) {
        self.instance_data_gt.remove(&system_instance_id);
        self.proxy.instance_data_rt.remove(&system_instance_id);
    }

    /// Update active streamed SVT frame and push render-thread data only when changed matching `PerInstanceTick`.
    pub fn per_instance_tick(
        &mut self,
        system_instance_id: u64,
        user_override: Option<&FSparseVolumeTextureAsset>,
    ) -> bool {
        let Some(gt) = self.instance_data_gt.get_mut(&system_instance_id) else {
            return false;
        };
        let Some(asset) = user_override.or(self.sparse_volume_texture.as_ref()) else {
            return false;
        };
        gt.num_frames = asset.get_num_frames();
        if let Some((slot, frame)) = asset.frame_at(gt.current_frame) {
            let changed = gt.current_frame_slot != Some(slot)
                || gt.current_texture_size != frame.resolution
                || gt.current_texture_mip_levels != frame.mip_levels;
            if changed {
                gt.current_frame_slot = Some(slot);
                gt.current_texture_size = frame.resolution;
                gt.current_texture_mip_levels = frame.mip_levels;
                let rt = self
                    .proxy
                    .instance_data_rt
                    .entry(system_instance_id)
                    .or_default();
                rt.frame = Some(frame.clone());
                rt.texture_size = frame.resolution;
                rt.mip_levels = frame.mip_levels;
                rt.num_frames = gt.num_frames;
                rt.rt_update_count = rt.rt_update_count.saturating_add(1);
            }
        }
        false
    }

    /// Compute mip-shifted texture dimensions matching `VMGetTextureDimensions`.
    pub fn vm_get_texture_dimensions(
        &self,
        system_instance_id: u64,
        mip_levels: &[i32],
    ) -> Vec<[i32; 3]> {
        let size = self
            .instance_data_gt
            .get(&system_instance_id)
            .map(|g| g.current_texture_size)
            .unwrap_or([0; 3]);
        mip_levels
            .iter()
            .map(|&mip| {
                let s = mip.clamp(0, 30) as u32;
                [
                    (size[0] >> s).max(1),
                    (size[1] >> s).max(1),
                    (size[2] >> s).max(1),
                ]
            })
            .collect()
    }

    /// Return mip level count for `system_instance_id` matching `VMGetNumMipLevels`.
    pub fn vm_get_num_mip_levels(&self, system_instance_id: u64) -> i32 {
        self.instance_data_gt
            .get(&system_instance_id)
            .map(|g| g.current_texture_mip_levels)
            .unwrap_or(0)
    }

    /// Queue frame rate and frame index to load on the next tick matching `VMRequestSparseVolumeTextureFrame`.
    pub fn vm_request_sparse_volume_texture_frame(
        &mut self,
        system_instance_id: u64,
        frame_rate: f32,
        frame: f32,
    ) -> bool {
        if let Some(gt) = self.instance_data_gt.get_mut(&system_instance_id) {
            gt.frame_rate = frame_rate;
            gt.current_frame = frame;
            true
        } else {
            false
        }
    }

    /// Return frame count for `system_instance_id` matching `VMGetNumFrames`.
    pub fn vm_get_num_frames(&self, system_instance_id: u64) -> i32 {
        self.instance_data_gt
            .get(&system_instance_id)
            .map(|g| g.num_frames)
            .unwrap_or(0)
    }

    /// Load an unfiltered voxel from the bound render-thread SVT frame matching `LoadSparseVolumeTexture`.
    pub fn load_sparse_volume_texture(
        &self,
        system_instance_id: u64,
        x: i32,
        y: i32,
        z: i32,
        mip_level: i32,
    ) -> ([f32; 4], [f32; 4]) {
        self.proxy
            .instance_data_rt
            .get(&system_instance_id)
            .and_then(|rt| rt.frame.as_ref())
            .map(|frame| frame.load_voxel(x, y, z, mip_level))
            .unwrap_or(([0.0; 4], [0.0; 4]))
    }

    /// Trilinearly sample the bound render-thread SVT frame matching `SampleSparseVolumeTexture`.
    pub fn sample_sparse_volume_texture(
        &self,
        system_instance_id: u64,
        uvw: [f32; 3],
    ) -> ([f32; 4], [f32; 4]) {
        self.proxy
            .instance_data_rt
            .get(&system_instance_id)
            .and_then(|rt| rt.frame.as_ref())
            .map(|frame| frame.sample_uvw(uvw))
            .unwrap_or(([0.0; 4], [0.0; 4]))
    }

    /// Build shader parameters matching `UNiagaraDataInterfaceSparseVolumeTexture::SetShaderParameters`.
    pub fn set_shader_parameters(
        &self,
        system_instance_id: u64,
    ) -> FNDISparseVolumeTextureShaderParameters {
        let Some(rt) = self.proxy.instance_data_rt.get(&system_instance_id) else {
            return FNDISparseVolumeTextureShaderParameters::default();
        };
        let Some(frame) = &rt.frame else {
            return FNDISparseVolumeTextureShaderParameters::default();
        };
        FNDISparseVolumeTextureShaderParameters {
            packed_uniforms_0: frame.packed_uniforms_0,
            packed_uniforms_1: frame.packed_uniforms_1,
            texture_size: rt.texture_size,
            mip_levels: rt.mip_levels,
            num_frames: rt.num_frames,
        }
    }

    /// Compare configuration equality matching `UNiagaraDataInterfaceSparseVolumeTexture::Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        self.sparse_volume_texture == other.sparse_volume_texture
            && self.sparse_volume_texture_user_parameter
                == other.sparse_volume_texture_user_parameter
            && self.blocking_streaming_requests == other.blocking_streaming_requests
    }

    /// Copy configuration properties to `destination` matching `CopyToInternal`.
    pub fn copy_to(&self, destination: &mut Self) {
        destination.sparse_volume_texture = self.sparse_volume_texture.clone();
        destination.sparse_volume_texture_user_parameter =
            self.sparse_volume_texture_user_parameter.clone();
        destination.blocking_streaming_requests = self.blocking_streaming_requests;
    }
}
