use hashbrown::HashMap;
use std::collections::VecDeque;

/// Volume cache serialization format matching UE `EVolumeCacheType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EVolumeCacheType {
    #[default]
    OpenVDB,
}

/// Sparse voxel entry produced when pruning empty voxels matching OpenVDB sparse storage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSparseVolumeVoxel {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub value: [f32; 4],
}

/// Cached volume grid frame with metadata matching an OpenVDB file payload.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FVolumeCacheFileFrame {
    pub dense_resolution: [i32; 3],
    pub float_grid_storage: bool,
    pub voxels: Vec<[f32; 4]>,
    pub mem_usage_bytes: usize,
}

impl FVolumeCacheFileFrame {
    /// Construct a valid dense RGBA float frame with estimated memory usage in bytes.
    pub fn new(dense_resolution: [i32; 3], voxels: Vec<[f32; 4]>) -> Self {
        let mem_usage_bytes = voxels.len() * std::mem::size_of::<[f32; 4]>();
        Self {
            dense_resolution,
            float_grid_storage: false,
            voxels,
            mem_usage_bytes,
        }
    }
}

/// Render-thread 3D texture upload descriptor matching `FUpdateTexture3DData` copy paths.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FVolume3DTextureTarget {
    pub size_xyz: [i32; 3],
    pub row_pitch_floats: usize,
    pub depth_pitch_floats: usize,
    pub data: Vec<f32>,
}

impl FVolume3DTextureTarget {
    /// Allocate a pitched 3D RGBA float32 texture destination buffer.
    pub fn new(size_xyz: [i32; 3], row_pitch_floats: usize, depth_pitch_floats: usize) -> Self {
        let total = depth_pitch_floats.saturating_mul(size_xyz[2].max(0) as usize);
        Self {
            size_xyz,
            row_pitch_floats,
            depth_pitch_floats,
            data: vec![0.0; total],
        }
    }
}

/// Cached OpenVDB volume sequence manager matching `FOpenVDBCacheData` / `FVolumeCacheData`.
#[derive(Clone, Debug)]
pub struct FOpenVDBCacheData {
    pub dense_resolution: [i32; 3],
    pub dense_grid: Vec<[f32; 4]>,
    pub loaded_grids: HashMap<i32, FVolumeCacheFileFrame>,
    pub cache_queue: VecDeque<i32>,
    pub total_memory_usage_mb: i64,
    pub max_cpu_memory_mb: i64,
}

impl Default for FOpenVDBCacheData {
    /// Construct with sentinel resolution `[-1, -1, -1]` matching `FVolumeCacheData()`.
    fn default() -> Self {
        Self {
            dense_resolution: [-1, -1, -1],
            dense_grid: Vec::new(),
            loaded_grids: HashMap::new(),
            cache_queue: VecDeque::new(),
            total_memory_usage_mb: 0,
            max_cpu_memory_mb: 512,
        }
    }
}

impl FOpenVDBCacheData {
    /// Expand `{FrameIndex}` zero-padded `%03d` and normalize `//` matching `FVolumeCacheData::GetAssetPath`.
    pub fn get_asset_path(path_format: &str, frame_index: i32) -> String {
        let frame_str = format!("{frame_index:03}");
        let mut out = path_format.replace("{FrameIndex}", &frame_str);
        while out.contains("//") {
            out = out.replace("//", "/");
        }
        out
    }

    /// Initialize dense voxel staging buffer for `resolution` matching `FOpenVDBCacheData::Init`.
    pub fn init(&mut self, resolution: [i32; 3]) {
        let count = (resolution[0].max(0) as usize)
            .saturating_mul(resolution[1].max(0) as usize)
            .saturating_mul(resolution[2].max(0) as usize);
        self.dense_grid.clear();
        self.dense_grid.resize(count, [0.0; 4]);
        if self.loaded_grids.is_empty() {
            self.total_memory_usage_mb = 0;
        }
    }

    /// Load a frame into memory (evicting oldest FIFO frame when over `max_cpu_memory_mb`) matching `LoadFile`.
    pub fn load_file<F>(&mut self, path_format: &str, frame: i32, mut loader: F) -> bool
    where
        F: FnMut(&str, i32) -> Option<FVolumeCacheFileFrame>,
    {
        if let Some(existing) = self.loaded_grids.get(&frame).cloned() {
            self.copy_frame_to_dense(&existing);
            return true;
        }
        let full_path = Self::get_asset_path(path_format, frame);
        let Some(grid) = loader(&full_path, frame) else {
            return false;
        };
        if self.dense_resolution == [-1, -1, -1] {
            self.dense_resolution = grid.dense_resolution;
        } else if self.dense_resolution != grid.dense_resolution {
            return false;
        }
        if grid.float_grid_storage {
            return false;
        }
        let mem_mb = (grid.mem_usage_bytes / 1_000_000) as i64;
        self.total_memory_usage_mb += mem_mb;
        self.loaded_grids.insert(frame, grid.clone());
        self.cache_queue.push_back(frame);
        if self.total_memory_usage_mb > self.max_cpu_memory_mb
            && let Some(oldest) = self.cache_queue.pop_front()
        {
            self.unload_file(oldest);
        }
        self.copy_frame_to_dense(&grid);
        true
    }

    /// Unload a single cached frame and decrement memory usage matching `UnloadFile`.
    pub fn unload_file(&mut self, frame: i32) -> bool {
        if let Some(removed) = self.loaded_grids.remove(&frame) {
            let mem_mb = (removed.mem_usage_bytes / 1_000_000) as i64;
            self.total_memory_usage_mb = (self.total_memory_usage_mb - mem_mb).max(0);
            return true;
        }
        false
    }

    /// Load an inclusive range of frames `[start..=end]` matching `LoadRange`.
    pub fn load_range<F>(&mut self, path_format: &str, start: i32, end: i32, mut loader: F) -> bool
    where
        F: FnMut(&str, i32) -> Option<FVolumeCacheFileFrame>,
    {
        for frame in start..=end {
            if !self.load_file(path_format, frame, &mut loader) {
                return false;
            }
        }
        true
    }

    /// Evict all cached grids and reset memory accounting matching `UnloadAll`.
    pub fn unload_all(&mut self) {
        self.loaded_grids.clear();
        self.cache_queue.clear();
        self.total_memory_usage_mb = 0;
    }

    /// Copy dense voxel data into a pitched 3D texture destination matching `Fill3DTexture_RenderThread`.
    pub fn fill_3d_texture_render_thread(
        &self,
        frame: i32,
        target: &mut FVolume3DTextureTarget,
    ) -> bool {
        if !self.loaded_grids.contains_key(&frame) {
            return false;
        }
        if target.size_xyz != self.dense_resolution {
            return true;
        }
        let rx = self.dense_resolution[0].max(0) as usize;
        let ry = self.dense_resolution[1].max(0) as usize;
        let rz = self.dense_resolution[2].max(0) as usize;
        let row_floats = rx * 4;
        let slice_floats = ry * row_floats;
        if target.row_pitch_floats != row_floats || target.depth_pitch_floats != slice_floats {
            for z in 0..rz {
                for y in 0..ry {
                    let dst_base = z * target.depth_pitch_floats + y * target.row_pitch_floats;
                    for x in 0..rx {
                        let voxel = self.dense_grid[(z * ry + y) * rx + x];
                        let d = dst_base + x * 4;
                        if d + 4 <= target.data.len() {
                            target.data[d..d + 4].copy_from_slice(&voxel);
                        }
                    }
                }
            }
        } else {
            for (idx, voxel) in self.dense_grid.iter().enumerate() {
                let d = idx * 4;
                if d + 4 <= target.data.len() {
                    target.data[d..d + 4].copy_from_slice(voxel);
                }
            }
        }
        true
    }

    /// Re-initialize dense buffer if needed and copy `grid` voxels into it.
    fn copy_frame_to_dense(&mut self, grid: &FVolumeCacheFileFrame) {
        let expected = (self.dense_resolution[0].max(0) as usize)
            .saturating_mul(self.dense_resolution[1].max(0) as usize)
            .saturating_mul(self.dense_resolution[2].max(0) as usize);
        if self.dense_grid.len() != expected {
            self.init(self.dense_resolution);
        }
        let copy_len = expected.min(grid.voxels.len());
        self.dense_grid[..copy_len].copy_from_slice(&grid.voxels[..copy_len]);
    }
}

/// Volume cache UObject asset wrapper matching UE `UVolumeCache`.
#[derive(Clone, Debug)]
pub struct UVolumeCache {
    pub file_path: String,
    pub cache_type: EVolumeCacheType,
    pub resolution: [i32; 3],
    pub frame_range_start: i32,
    pub frame_range_end: i32,
    pub cached_volume_files: Option<FOpenVDBCacheData>,
}

impl Default for UVolumeCache {
    /// Construct a default `UVolumeCache` targeting OpenVDB format.
    fn default() -> Self {
        Self {
            file_path: String::new(),
            cache_type: EVolumeCacheType::OpenVDB,
            resolution: [0; 3],
            frame_range_start: 0,
            frame_range_end: 0,
            cached_volume_files: None,
        }
    }
}

impl UVolumeCache {
    /// Initialize backing `FOpenVDBCacheData` storage matching `UVolumeCache::InitData`.
    pub fn init_data(&mut self) {
        let mut data = FOpenVDBCacheData::default();
        data.init(self.resolution);
        self.cached_volume_files = Some(data);
    }

    /// Load a single frame lazily initializing backing data matching `UVolumeCache::LoadFile`.
    pub fn load_file<F>(&mut self, frame: i32, loader: F) -> bool
    where
        F: FnMut(&str, i32) -> Option<FVolumeCacheFileFrame>,
    {
        if self.cached_volume_files.is_none() {
            self.init_data();
        }
        if let Some(cache) = self.cached_volume_files.as_mut() {
            cache.load_file(&self.file_path, frame, loader)
        } else {
            false
        }
    }

    /// Unload a single frame matching `UVolumeCache::UnloadFile`.
    pub fn unload_file(&mut self, frame: i32) -> bool {
        if self.cached_volume_files.is_none() {
            self.init_data();
        }
        self.cached_volume_files
            .as_mut()
            .is_some_and(|c| c.unload_file(frame))
    }

    /// Load the configured `[frame_range_start..=frame_range_end]` range matching `UVolumeCache::LoadRange`.
    pub fn load_range<F>(&mut self, loader: F) -> bool
    where
        F: FnMut(&str, i32) -> Option<FVolumeCacheFileFrame>,
    {
        if self.cached_volume_files.is_none() {
            self.init_data();
        }
        if let Some(cache) = self.cached_volume_files.as_mut() {
            cache.load_range(
                &self.file_path,
                self.frame_range_start,
                self.frame_range_end,
                loader,
            )
        } else {
            false
        }
    }

    /// Unload all cached frames matching `UVolumeCache::UnloadAll`.
    pub fn unload_all(&mut self) {
        if let Some(cache) = self.cached_volume_files.as_mut() {
            cache.unload_all();
        }
    }

    /// Format the asset path for `frame` matching `UVolumeCache::GetAssetPath`.
    pub fn get_asset_path(&self, frame: i32) -> String {
        FOpenVDBCacheData::get_asset_path(&self.file_path, frame)
    }
}

/// Prune zero voxels from dense RGBA image data matching `OpenVDBTools::WriteImageDataToOpenVDBFile`.
pub fn prune_dense_image_to_sparse_voxels(
    image_size: [i32; 3],
    image_data: &[[f32; 4]],
) -> Vec<FSparseVolumeVoxel> {
    let mut sparse = Vec::new();
    let rx = image_size[0].max(0) as usize;
    let ry = image_size[1].max(0) as usize;
    let rz = image_size[2].max(0) as usize;
    for z in 0..rz {
        for y in 0..ry {
            for x in 0..rx {
                let idx = x + y * rx + z * rx * ry;
                if let Some(&v) = image_data.get(idx)
                    && (v[0] != 0.0 || v[1] != 0.0 || v[2] != 0.0 || v[3] != 0.0)
                {
                    sparse.push(FSparseVolumeVoxel {
                        x: x as i32,
                        y: y as i32,
                        z: z as i32,
                        value: v,
                    });
                }
            }
        }
    }
    sparse
}
