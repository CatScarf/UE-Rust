use hashbrown::HashMap;

/// Single 3D voxel frame stored in a volume cache sequence.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FVolumeCacheFrame {
    pub resolution: [i32; 3],
    pub voxels: Vec<[f32; 4]>,
}

impl FVolumeCacheFrame {
    /// Load an unfiltered voxel clamped to volume bounds.
    pub fn get_voxel(&self, x: i32, y: i32, z: i32) -> [f32; 4] {
        if self.resolution[0] <= 0 || self.resolution[1] <= 0 || self.resolution[2] <= 0 {
            return [0.0; 4];
        }
        let cx = x.clamp(0, self.resolution[0] - 1) as usize;
        let cy = y.clamp(0, self.resolution[1] - 1) as usize;
        let cz = z.clamp(0, self.resolution[2] - 1) as usize;
        let rx = self.resolution[0] as usize;
        let ry = self.resolution[1] as usize;
        self.voxels
            .get((cz * ry + cy) * rx + cx)
            .copied()
            .unwrap_or([0.0; 4])
    }

    /// Trilinearly sample clamped UVW coordinates `[0, 1]^3`.
    pub fn sample_uvw(&self, uvw: [f32; 3]) -> [f32; 4] {
        if self.resolution[0] <= 0 || self.resolution[1] <= 0 || self.resolution[2] <= 0 {
            return [0.0; 4];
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
        let mut out = [0.0f32; 4];
        for (kz, wz) in [(z0, 1.0 - tz), (z1, tz)] {
            for (ky, wy) in [(y0, 1.0 - ty), (y1, ty)] {
                for (kx, wx) in [(x0, 1.0 - tx), (x1, tx)] {
                    let w = wx * wy * wz;
                    let v = self.get_voxel(kx, ky, kz);
                    for c in 0..4 {
                        out[c] += v[c] * w;
                    }
                }
            }
        }
        out
    }
}

/// Multi-frame 3D volume cache asset matching `UVolumeCache` / `FVolumeCacheData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FVolumeCacheAsset {
    pub resolution: [i32; 3],
    pub frames: HashMap<i32, FVolumeCacheFrame>,
    pub loaded_frames: Vec<i32>,
}

impl FVolumeCacheAsset {
    /// Load and mark `frame_index` resident if present matching `UVolumeCache::LoadFile`.
    pub fn load_file(&mut self, frame_index: i32) -> bool {
        if self.frames.contains_key(&frame_index) {
            if !self.loaded_frames.contains(&frame_index) {
                self.loaded_frames.push(frame_index);
            }
            true
        } else {
            false
        }
    }

    /// Retrieve cached 3D voxel data for `frame_index` matching `FVolumeCacheData::Fill3DTexture`.
    pub fn fill_3d_texture(&self, frame_index: i32) -> Option<FVolumeCacheFrame> {
        self.frames.get(&frame_index).cloned()
    }
}

/// Game-thread per-instance state matching `FVolumeCacheInstanceData_GameThread`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FVolumeCacheInstanceDataGT {
    pub curr_frame: i32,
    pub prev_frame: i32,
    pub num_cells: [i32; 3],
    pub read_file: bool,
}

impl Default for FVolumeCacheInstanceDataGT {
    /// Construct with UE defaults (`prev_frame = -1`).
    fn default() -> Self {
        Self {
            curr_frame: 0,
            prev_frame: -1,
            num_cells: [0; 3],
            read_file: false,
        }
    }
}

/// Render-thread per-instance state matching `FVolumeCacheInstanceData_RenderThread`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FVolumeCacheInstanceDataRT {
    pub curr_frame: i32,
    pub read_file: bool,
    pub texture_size: [f32; 3],
    pub resolved_texture: Option<FVolumeCacheFrame>,
    pub volume_cache_data: Option<FVolumeCacheAsset>,
}

/// Shader parameters matching `UNiagaraDataInterfaceVolumeCache::FShaderParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNDIVolumeCacheShaderParameters {
    pub texture_size: [f32; 3],
    pub has_resolved_texture: bool,
}

/// Render-thread proxy matching `FNiagaraDataInterfaceVolumeCacheProxy`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataInterfaceVolumeCacheProxy {
    pub instance_data_rt: HashMap<u64, FVolumeCacheInstanceDataRT>,
}

impl FNiagaraDataInterfaceVolumeCacheProxy {
    /// Consume game-thread frame/read state into render-thread storage matching `ConsumePerInstanceDataFromGameThread`.
    pub fn consume_per_instance_data_from_gt(
        &mut self,
        instance_id: u64,
        from_gt: &FVolumeCacheInstanceDataGT,
    ) {
        if let Some(rt) = self.instance_data_rt.get_mut(&instance_id) {
            rt.curr_frame = from_gt.curr_frame;
            rt.read_file = from_gt.read_file;
            rt.texture_size = [
                from_gt.num_cells[0] as f32,
                from_gt.num_cells[1] as f32,
                from_gt.num_cells[2] as f32,
            ];
        }
    }

    /// Populate the 3D texture on input stages when `read_file` is enabled matching `PreStage`.
    pub fn pre_stage(&mut self, instance_id: u64, is_input_stage: bool) {
        if let Some(rt) = self.instance_data_rt.get_mut(&instance_id)
            && is_input_stage
            && rt.read_file
            && let Some(cache) = &rt.volume_cache_data
            && let Some(frame) = cache.fill_3d_texture(rt.curr_frame)
        {
            rt.resolved_texture = Some(frame);
        }
    }
}

/// Volume cache playback data interface matching `UNiagaraDataInterfaceVolumeCache`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterfaceVolumeCache {
    pub volume_cache: Option<FVolumeCacheAsset>,
    pub system_instances_to_proxy_data_gt: HashMap<u64, FVolumeCacheInstanceDataGT>,
    pub proxy: FNiagaraDataInterfaceVolumeCacheProxy,
}

impl UNiagaraDataInterfaceVolumeCache {
    /// Supported GPU HLSL function names matching `GetFunctionHLSL`.
    pub const GPU_FUNCTIONS: [&'static str; 4] = [
        "SampleCurrentFrameValue",
        "GetCurrentFrameNumCells",
        "GetCurrentFrameValue",
        "IndexToUnit",
    ];

    /// Return true for both CPU and GPU simulation targets matching `CanExecuteOnTarget`.
    pub fn can_execute_on_target(&self) -> bool {
        true
    }

    /// Return true when `function_name` is a supported GPU function.
    pub fn supports_gpu_function(function_name: &str) -> bool {
        Self::GPU_FUNCTIONS.contains(&function_name)
    }

    /// Initialize per-instance game-thread and render-thread data matching `InitPerInstanceData`.
    pub fn init_per_instance_data(&mut self, system_instance_id: u64) -> bool {
        let mut gt = FVolumeCacheInstanceDataGT::default();
        if let Some(cache) = &self.volume_cache {
            gt.num_cells = cache.resolution;
            self.proxy.instance_data_rt.insert(
                system_instance_id,
                FVolumeCacheInstanceDataRT {
                    volume_cache_data: Some(cache.clone()),
                    ..Default::default()
                },
            );
        }
        self.system_instances_to_proxy_data_gt
            .insert(system_instance_id, gt);
        true
    }

    /// Destroy game-thread and render-thread per-instance data matching `DestroyPerInstanceData`.
    pub fn destroy_per_instance_data(&mut self, system_instance_id: u64) {
        self.system_instances_to_proxy_data_gt
            .remove(&system_instance_id);
        self.proxy.instance_data_rt.remove(&system_instance_id);
    }

    /// Snapshot game-thread state for render-thread transfer matching `ProvidePerInstanceDataForRenderThread`.
    pub fn provide_per_instance_data_for_rt(
        &self,
        system_instance_id: u64,
    ) -> Option<FVolumeCacheInstanceDataGT> {
        self.system_instances_to_proxy_data_gt
            .get(&system_instance_id)
            .copied()
    }

    /// Set the current playback frame and load cache data matching `SetFrame`.
    pub fn set_frame(&mut self, system_instance_id: u64, frame: i32) -> bool {
        let Some(gt) = self
            .system_instances_to_proxy_data_gt
            .get_mut(&system_instance_id)
        else {
            return false;
        };
        gt.prev_frame = gt.curr_frame;
        gt.curr_frame = frame;
        if let Some(cache) = self.volume_cache.as_mut() {
            let _ = cache.load_file(frame);
        }
        true
    }

    /// Toggle file reading for `system_instance_id` matching `ReadFile`.
    pub fn read_file(&mut self, system_instance_id: u64, read: bool) -> bool {
        if let Some(gt) = self
            .system_instances_to_proxy_data_gt
            .get_mut(&system_instance_id)
        {
            gt.read_file = read;
            true
        } else {
            false
        }
    }

    /// Return grid cell dimensions matching `GetNumCells`.
    pub fn get_num_cells(&self, system_instance_id: u64) -> [i32; 3] {
        self.system_instances_to_proxy_data_gt
            .get(&system_instance_id)
            .map(|g| g.num_cells)
            .unwrap_or([0; 3])
    }

    /// Convert voxel index coordinates to unit `[0, 1]` UVW coordinates matching `IndexToUnit`.
    pub fn index_to_unit(&self, system_instance_id: u64, index: [f32; 3]) -> [f32; 3] {
        let cells = self.get_num_cells(system_instance_id);
        [
            if cells[0] > 0 {
                (index[0] + 0.5) / cells[0] as f32
            } else {
                0.0
            },
            if cells[1] > 0 {
                (index[1] + 0.5) / cells[1] as f32
            } else {
                0.0
            },
            if cells[2] > 0 {
                (index[2] + 0.5) / cells[2] as f32
            } else {
                0.0
            },
        ]
    }

    /// Trilinearly sample the resolved 3D volume texture matching `SampleCurrentFrameValue`.
    pub fn sample_current_frame_value(&self, system_instance_id: u64, uvw: [f32; 3]) -> [f32; 4] {
        self.proxy
            .instance_data_rt
            .get(&system_instance_id)
            .and_then(|rt| rt.resolved_texture.as_ref())
            .map(|tex| tex.sample_uvw(uvw))
            .unwrap_or([0.0; 4])
    }

    /// Load an unfiltered voxel from the resolved 3D volume texture matching `GetCurrentFrameValue`.
    pub fn get_current_frame_value(
        &self,
        system_instance_id: u64,
        x: i32,
        y: i32,
        z: i32,
    ) -> [f32; 4] {
        self.proxy
            .instance_data_rt
            .get(&system_instance_id)
            .and_then(|rt| rt.resolved_texture.as_ref())
            .map(|tex| tex.get_voxel(x, y, z))
            .unwrap_or([0.0; 4])
    }

    /// Build shader parameters matching `UNiagaraDataInterfaceVolumeCache::SetShaderParameters`.
    pub fn set_shader_parameters(
        &self,
        system_instance_id: u64,
    ) -> FNDIVolumeCacheShaderParameters {
        if let Some(rt) = self.proxy.instance_data_rt.get(&system_instance_id)
            && rt.resolved_texture.is_some()
        {
            return FNDIVolumeCacheShaderParameters {
                texture_size: rt.texture_size,
                has_resolved_texture: true,
            };
        }
        FNDIVolumeCacheShaderParameters::default()
    }

    /// Expand `{SavedDir}` and zero-padded `{FrameIndex}` placeholders matching `GetAssetPath`.
    pub fn get_asset_path(saved_dir: &str, path_format: &str, frame_index: i32) -> String {
        let frame_str = format!("{frame_index:03}");
        let mut out = path_format
            .replace("{SavedDir}", saved_dir)
            .replace("{FrameIndex}", &frame_str);
        while out.contains("//") {
            out = out.replace("//", "/");
        }
        out
    }

    /// Compare configuration equality matching `UNiagaraDataInterfaceVolumeCache::Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        self.volume_cache == other.volume_cache
    }

    /// Copy configuration properties to `destination` matching `CopyToInternal`.
    pub fn copy_to(&self, destination: &mut Self) {
        destination.volume_cache = self.volume_cache.clone();
    }
}
