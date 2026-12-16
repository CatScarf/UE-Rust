use hashbrown::HashMap;

/// Default maximum adjacent triangles stored per vertex matching `FSkeletalMeshConnectivityProxy::MaxAdjacentTriangleCount`.
pub const MAX_ADJACENT_TRIANGLE_COUNT: usize = 8;

/// Index format for skeletal mesh adjacency buffers matching `ENDISkelMesh_AdjacencyTriangleIndexFormat`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENDISkelMeshAdjacencyTriangleIndexFormat {
    #[default]
    Full,
    Half,
}

/// Connectivity access requirements matching `FSkeletalMeshConnectivityUsage`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FSkeletalMeshConnectivityUsage {
    pub requires_cpu_access: bool,
    pub requires_gpu_access: bool,
}

/// CPU-side LOD mesh snapshot matching the inputs read from `FSkeletalMeshLODRenderData`.
#[derive(Clone, Debug, Default)]
pub struct FSkelMeshConnectivityLodInput {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub allow_cpu_access: bool,
}

/// GPU adjacency buffer proxy matching `FSkeletalMeshConnectivityProxy`.
#[derive(Clone, Debug, Default)]
pub struct FSkeletalMeshConnectivityProxy {
    pub adjacency_resource: Vec<u8>,
    pub index_format: ENDISkelMeshAdjacencyTriangleIndexFormat,
    pub max_adjacent_triangle_count: usize,
    pub gpu_memory_usage: usize,
    pub rhi_initialized: bool,
}

impl FSkeletalMeshConnectivityProxy {
    /// Build the adjacency resource matching `FSkeletalMeshConnectivityProxy::Initialize`.
    pub fn initialize(
        &mut self,
        lod_data: &FSkelMeshConnectivityLodInput,
        index_format: ENDISkelMeshAdjacencyTriangleIndexFormat,
        max_adjacency_count: usize,
    ) -> bool {
        self.index_format = index_format;
        self.max_adjacent_triangle_count = max_adjacency_count;
        match index_format {
            ENDISkelMeshAdjacencyTriangleIndexFormat::Full => build_adjacency_buffer_u32(
                &lod_data.positions,
                &lod_data.indices,
                max_adjacency_count,
                true,
                &mut self.adjacency_resource,
            ),
            ENDISkelMeshAdjacencyTriangleIndexFormat::Half => build_adjacency_buffer_u16(
                &lod_data.positions,
                &lod_data.indices,
                max_adjacency_count,
                true,
                &mut self.adjacency_resource,
            ),
        }
    }

    /// Initialize RHI tracking state matching `InitRHI`.
    pub fn init_rhi(&mut self) {
        self.gpu_memory_usage = self.adjacency_resource.len();
        self.rhi_initialized = true;
    }

    /// Release RHI tracking state matching `ReleaseRHI`.
    pub fn release_rhi(&mut self) {
        self.rhi_initialized = false;
        self.gpu_memory_usage = 0;
    }

    /// Decode one adjacent triangle index for `(vertex_index, adjacency_index)` from the packed buffer.
    pub fn read_adjacent_triangle(
        &self,
        vertex_index: usize,
        adjacency_index: usize,
    ) -> Option<u32> {
        if adjacency_index >= self.max_adjacent_triangle_count {
            return None;
        }
        let elem = vertex_index * self.max_adjacent_triangle_count + adjacency_index;
        match self.index_format {
            ENDISkelMeshAdjacencyTriangleIndexFormat::Full => {
                let off = elem * 4;
                let slice = self.adjacency_resource.get(off..off + 4)?;
                let val = u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]);
                (val != u32::MAX).then_some(val)
            }
            ENDISkelMeshAdjacencyTriangleIndexFormat::Half => {
                let off = elem * 2;
                let slice = self.adjacency_resource.get(off..off + 2)?;
                let val = u16::from_le_bytes([slice[0], slice[1]]);
                (val != u16::MAX).then_some(u32::from(val))
            }
        }
    }
}

/// Skeletal mesh connectivity tracker matching UE `FSkeletalMeshConnectivity`.
#[derive(Clone, Debug)]
pub struct FSkeletalMeshConnectivity {
    pub mesh_id: u64,
    pub mesh_name: String,
    pub lod_index: i32,
    pub gpu_user_count: usize,
    pub proxy: Option<FSkeletalMeshConnectivityProxy>,
}

impl FSkeletalMeshConnectivity {
    /// Construct a connectivity entry for `(mesh_id, lod_index)`.
    pub fn new(mesh_id: u64, mesh_name: impl Into<String>, lod_index: i32) -> Self {
        Self {
            mesh_id,
            mesh_name: mesh_name.into(),
            lod_index,
            gpu_user_count: 0,
            proxy: None,
        }
    }

    /// Return true when at least one GPU user holds a handle (`IsUsed`).
    pub fn is_used(&self) -> bool {
        self.gpu_user_count > 0
    }

    /// Return true when no users remain (`CanBeDestroyed`).
    pub fn can_be_destroyed(&self) -> bool {
        !self.is_used()
    }

    /// Return true when active and matching `(mesh_id, lod_index)` (`CanBeUsed`).
    pub fn can_be_used(&self, mesh_id: u64, lod_index: i32) -> bool {
        self.is_used() && self.lod_index == lod_index && self.mesh_id == mesh_id
    }

    /// Validate that CPU access is enabled and LOD render data exists (`IsValidMeshObject`).
    pub fn is_valid_mesh_object(lod_data: Option<&FSkelMeshConnectivityLodInput>) -> bool {
        lod_data.is_some_and(|d| d.allow_cpu_access && !d.positions.is_empty())
    }

    /// Register a connectivity user, initializing the GPU proxy on first GPU user (`RegisterUser`).
    pub fn register_user(
        &mut self,
        usage: FSkeletalMeshConnectivityUsage,
        lod_data: Option<&FSkelMeshConnectivityLodInput>,
        index_format: ENDISkelMeshAdjacencyTriangleIndexFormat,
    ) {
        if usage.requires_gpu_access {
            let prev = self.gpu_user_count;
            self.gpu_user_count += 1;
            if prev == 0 {
                let mut proxy = FSkeletalMeshConnectivityProxy::default();
                if let Some(data) = lod_data
                    && proxy.initialize(data, index_format, MAX_ADJACENT_TRIANGLE_COUNT)
                {
                    proxy.init_rhi();
                    self.proxy = Some(proxy);
                }
            }
        }
    }

    /// Unregister a connectivity user, releasing the GPU proxy when count hits zero (`UnregisterUser`).
    pub fn unregister_user(&mut self, usage: FSkeletalMeshConnectivityUsage) {
        if usage.requires_gpu_access && self.gpu_user_count > 0 {
            self.gpu_user_count -= 1;
            if self.gpu_user_count == 0 {
                self.release();
            }
        }
    }

    /// Release any active GPU proxy matching `Release`.
    pub fn release(&mut self) {
        if let Some(mut proxy) = self.proxy.take() {
            proxy.release_rhi();
        }
    }

    /// Return the mesh path name or `"<none>"` matching `GetMeshName`.
    pub fn get_mesh_name(&self) -> &str {
        if self.mesh_name.is_empty() {
            "<none>"
        } else {
            &self.mesh_name
        }
    }
}

/// Build a 32-bit triangle adjacency buffer matching `BuildAdjacencyBuffer<uint32, SortBySize>`.
pub fn build_adjacency_buffer_u32(
    positions: &[[f32; 3]],
    indices: &[u32],
    max_adjacency_count: usize,
    sort_by_size: bool,
    out_buffer: &mut Vec<u8>,
) -> bool {
    let triangle_count = indices.len() / 3;
    if triangle_count >= (u32::MAX - 1) as usize || max_adjacency_count == 0 {
        return false;
    }
    let table = build_adjacency_table(positions, indices, max_adjacency_count, sort_by_size);
    let raw_size = table.len() * 4;
    let padded = raw_size.div_ceil(4) * 4;
    out_buffer.clear();
    out_buffer.reserve(padded);
    for val in table {
        out_buffer.extend_from_slice(&val.to_le_bytes());
    }
    out_buffer.resize(padded, 0xFF);
    true
}

/// Build a 16-bit triangle adjacency buffer matching `BuildAdjacencyBuffer<uint16, SortBySize>`.
pub fn build_adjacency_buffer_u16(
    positions: &[[f32; 3]],
    indices: &[u32],
    max_adjacency_count: usize,
    sort_by_size: bool,
    out_buffer: &mut Vec<u8>,
) -> bool {
    let triangle_count = indices.len() / 3;
    if triangle_count >= usize::from(u16::MAX - 1) || max_adjacency_count == 0 {
        return false;
    }
    let table = build_adjacency_table(positions, indices, max_adjacency_count, sort_by_size);
    let raw_size = table.len() * 2;
    let padded = raw_size.div_ceil(4) * 4;
    out_buffer.clear();
    out_buffer.reserve(padded);
    for val in table {
        let packed = if val == u32::MAX {
            u16::MAX
        } else {
            val as u16
        };
        out_buffer.extend_from_slice(&packed.to_le_bytes());
    }
    out_buffer.resize(padded, 0xFF);
    true
}

/// Build per-vertex sorted adjacent triangle lists deduplicating co-located vertices matching UE `BuildAdjacencyBuffer`.
fn build_adjacency_table(
    positions: &[[f32; 3]],
    indices: &[u32],
    max_adjacency_count: usize,
    sort_by_size: bool,
) -> Vec<u32> {
    let vertex_count = positions.len();
    let triangle_count = indices.len() / 3;
    let mut adjacency = vec![u32::MAX; vertex_count * max_adjacency_count];
    let mut unique_index_map: HashMap<[u32; 3], usize> = HashMap::new();
    let mut redirection: Vec<usize> = (0..vertex_count).collect();
    let mut triangle_sizes = if sort_by_size {
        vec![0.0f32; triangle_count]
    } else {
        Vec::new()
    };

    for tri_idx in 0..triangle_count {
        let v = [
            indices[tri_idx * 3] as usize,
            indices[tri_idx * 3 + 1] as usize,
            indices[tri_idx * 3 + 2] as usize,
        ];
        if v[0] >= vertex_count || v[1] >= vertex_count || v[2] >= vertex_count {
            continue;
        }
        let p = [positions[v[0]], positions[v[1]], positions[v[2]]];
        if sort_by_size {
            triangle_sizes[tri_idx] = triangle_area(p[0], p[1], p[2]);
        }
        for (&vi, &pos) in v.iter().zip(p.iter()) {
            let key = [pos[0].to_bits(), pos[1].to_bits(), pos[2].to_bits()];
            let canonical = *unique_index_map.entry(key).or_insert(vi);
            redirection[vi] = canonical;
            let row = &mut adjacency
                [canonical * max_adjacency_count..(canonical + 1) * max_adjacency_count];
            insert_adjacent_triangle(row, tri_idx as u32, sort_by_size, &triangle_sizes);
        }
    }

    for (vertex_it, &sibling) in redirection.iter().enumerate().take(vertex_count).skip(1) {
        if sibling != vertex_it {
            let src_start = sibling * max_adjacency_count;
            let dst_start = vertex_it * max_adjacency_count;
            let copy: Vec<u32> = adjacency[src_start..src_start + max_adjacency_count].to_vec();
            adjacency[dst_start..dst_start + max_adjacency_count].copy_from_slice(&copy);
        }
    }
    adjacency
}

/// Insert `tri_idx` into a fixed-length sorted adjacency row matching UE's shift-down loop.
fn insert_adjacent_triangle(
    row: &mut [u32],
    tri_idx: u32,
    sort_by_size: bool,
    triangle_sizes: &[f32],
) {
    let len = row.len();
    for ins in 0..len {
        let test = row[ins];
        if test == u32::MAX {
            row[ins] = tri_idx;
            return;
        }
        let higher_priority = if sort_by_size {
            triangle_sizes[tri_idx as usize] > triangle_sizes[test as usize]
        } else {
            tri_idx < test
        };
        if higher_priority {
            let mut shift = len - 1;
            while shift > ins && row[shift - 1] == u32::MAX {
                shift -= 1;
            }
            while shift > ins {
                row[shift] = row[shift - 1];
                shift -= 1;
            }
            row[ins] = tri_idx;
            return;
        }
    }
}

/// Compute `0.5 * |(p2 - p0) x (p1 - p0)|` matching UE `BuildAdjacencyBuffer`.
fn triangle_area(p0: [f32; 3], p1: [f32; 3], p2: [f32; 3]) -> f32 {
    let a = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
    let b = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
    let cx = a[1] * b[2] - a[2] * b[1];
    let cy = a[2] * b[0] - a[0] * b[2];
    let cz = a[0] * b[1] - a[1] * b[0];
    0.5 * (cx * cx + cy * cy + cz * cz).sqrt()
}
