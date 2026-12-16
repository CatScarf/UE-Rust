use crate::niagara_uv_quad_tree::{FNiagaraUvBox2D, FNiagaraUvQuadTree};

/// Default quadtree node capacity used by `FMeshUvMapping` (`8`).
pub const MESH_UV_QUADTREE_NODE_CAPACITY: usize = 8;

/// Default quadtree max depth used by `FMeshUvMapping` (`8`).
pub const MESH_UV_QUADTREE_MAX_DEPTH: usize = 8;

/// Usage flags requested by a UV mapping handle matching `FMeshUvMappingUsage`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FMeshUvMappingUsage {
    pub requires_cpu_access: bool,
    pub requires_gpu_access: bool,
}

/// GPU buffer proxy storing a frozen `PF_R32_SINT` quadtree (`FMeshUvMappingBufferProxy`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FMeshUvMappingBufferProxy {
    pub frozen_quad_tree: Vec<i32>,
    pub gpu_memory_usage_bytes: usize,
    pub rhi_initialized: bool,
}

impl FMeshUvMappingBufferProxy {
    /// Freeze the CPU quadtree into this buffer proxy (`Initialize`).
    pub fn initialize(&mut self, uv_mapping: &FMeshUvMapping) {
        self.frozen_quad_tree = uv_mapping.freeze_quad_tree();
    }

    /// Simulate RHI buffer allocation and memory accounting (`InitRHI`).
    pub fn init_rhi(&mut self) {
        self.gpu_memory_usage_bytes = self.frozen_quad_tree.len() * std::mem::size_of::<i32>();
        self.rhi_initialized = true;
    }

    /// Release GPU resources and zero memory accounting (`ReleaseRHI`).
    pub fn release_rhi(&mut self) {
        self.gpu_memory_usage_bytes = 0;
        self.rhi_initialized = false;
    }
}

/// Reference-counted CPU/GPU UV quadtree cache matching UE `FMeshUvMapping`.
#[derive(Clone, Debug)]
pub struct FMeshUvMapping {
    pub lod_index: i32,
    pub uv_set_index: i32,
    pub triangle_index_quad_tree: FNiagaraUvQuadTree,
    pub frozen_quad_tree_proxy: Option<FMeshUvMappingBufferProxy>,
    pub cpu_quad_tree_user_count: usize,
    pub gpu_quad_tree_user_count: usize,
    pub build_count: u32,
}

impl FMeshUvMapping {
    /// Construct a mesh UV mapping for `(lod_index, uv_set_index)` with capacity 8 and max depth 8.
    pub fn new(lod_index: i32, uv_set_index: i32) -> Self {
        Self {
            lod_index,
            uv_set_index,
            triangle_index_quad_tree: FNiagaraUvQuadTree::new(
                MESH_UV_QUADTREE_NODE_CAPACITY,
                MESH_UV_QUADTREE_MAX_DEPTH,
            ),
            frozen_quad_tree_proxy: None,
            cpu_quad_tree_user_count: 0,
            gpu_quad_tree_user_count: 0,
            build_count: 0,
        }
    }

    /// Insert triangle UV bounds into the quadtree.
    pub fn insert_triangle_uvs(&mut self, triangle_index: i32, uvs: [[f64; 2]; 3]) {
        let min_u = uvs[0][0].min(uvs[1][0]).min(uvs[2][0]);
        let min_v = uvs[0][1].min(uvs[1][1]).min(uvs[2][1]);
        let max_u = uvs[0][0].max(uvs[1][0]).max(uvs[2][0]);
        let max_v = uvs[0][1].max(uvs[1][1]).max(uvs[2][1]);
        self.triangle_index_quad_tree.insert(
            triangle_index,
            FNiagaraUvBox2D::new([min_u, min_v], [max_u, max_v]),
        );
    }

    /// Serialize CPU quadtree to flat `i32` buffer matching `FreezeQuadTree`.
    pub fn freeze_quad_tree(&self) -> Vec<i32> {
        self.triangle_index_quad_tree.freeze()
    }

    /// Clear CPU quadtree matching `ReleaseQuadTree`.
    pub fn release_quad_tree(&mut self) {
        self.triangle_index_quad_tree.empty();
    }

    /// Build and initialize GPU frozen quadtree proxy matching `BuildGpuQuadTree`.
    pub fn build_gpu_quad_tree(&mut self) {
        let mut proxy = FMeshUvMappingBufferProxy::default();
        proxy.initialize(self);
        proxy.init_rhi();
        self.frozen_quad_tree_proxy = Some(proxy);
    }

    /// Release GPU quadtree proxy matching `ReleaseGpuQuadTree`.
    pub fn release_gpu_quad_tree(&mut self) {
        if let Some(mut proxy) = self.frozen_quad_tree_proxy.take() {
            proxy.release_rhi();
        }
    }

    /// Return whether any CPU or GPU users currently hold this mapping (`IsUsed`).
    pub fn is_used(&self) -> bool {
        self.cpu_quad_tree_user_count > 0 || self.gpu_quad_tree_user_count > 0
    }

    /// Return whether mapping has zero users and can be destroyed (`CanBeDestroyed`).
    pub fn can_be_destroyed(&self) -> bool {
        !self.is_used()
    }

    /// Register a CPU/GPU user and lazily build CPU/GPU quadtrees (`RegisterUser`).
    pub fn register_user<F>(&mut self, usage: FMeshUvMappingUsage, mut build_cpu_cb: F)
    where
        F: FnMut(&mut Self),
    {
        if usage.requires_cpu_access || usage.requires_gpu_access {
            if self.cpu_quad_tree_user_count == 0 {
                build_cpu_cb(self);
                self.build_count += 1;
            }
            self.cpu_quad_tree_user_count += 1;
        }
        if usage.requires_gpu_access {
            if self.gpu_quad_tree_user_count == 0 {
                self.build_gpu_quad_tree();
            }
            self.gpu_quad_tree_user_count += 1;
        }
    }

    /// Unregister a CPU/GPU user and release quadtrees when refcounts reach 0 (`UnregisterUser`).
    pub fn unregister_user(&mut self, usage: FMeshUvMappingUsage) {
        if (usage.requires_cpu_access || usage.requires_gpu_access)
            && self.cpu_quad_tree_user_count > 0
        {
            self.cpu_quad_tree_user_count -= 1;
            if self.cpu_quad_tree_user_count == 0 {
                self.release_quad_tree();
            }
        }
        if usage.requires_gpu_access && self.gpu_quad_tree_user_count > 0 {
            self.gpu_quad_tree_user_count -= 1;
            if self.gpu_quad_tree_user_count == 0 {
                self.release_gpu_quad_tree();
            }
        }
    }
}
