use crate::vector_vm::FVectorVMRandomStream;
use ue_core::transform::FTransform;

/// Per-instance CPU data for the skeletal mesh data interface.
#[derive(Clone, Debug)]
#[allow(non_camel_case_types)]
pub struct FNDISkeletalMesh_InstanceData {
    pub bone_names: Vec<String>,
    pub bone_transforms: Vec<FTransform>,
    pub previous_bone_transforms: Vec<FTransform>,
    pub positions: Vec<[f32; 3]>,
    pub tangent_bases: Vec<[[f32; 3]; 3]>,
    pub uvs: Vec<Vec<[f32; 2]>>,
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
    pub sockets: Vec<FTransform>,
    pub transform: FTransform,
    pub previous_transform: FTransform,
    pub delta_seconds: f32,
    pub filtered_bone_indices: Vec<i32>,
    pub excluded_bone_index: i32,
}

impl Default for FNDISkeletalMesh_InstanceData {
    /// Create an empty skeletal mesh state with identity transforms.
    fn default() -> Self {
        Self {
            bone_names: Vec::new(),
            bone_transforms: Vec::new(),
            previous_bone_transforms: Vec::new(),
            positions: Vec::new(),
            tangent_bases: Vec::new(),
            uvs: Vec::new(),
            colors: Vec::new(),
            indices: Vec::new(),
            sockets: Vec::new(),
            transform: FTransform::identity(),
            previous_transform: FTransform::identity(),
            delta_seconds: 0.0,
            filtered_bone_indices: Vec::new(),
            excluded_bone_index: -1,
        }
    }
}

impl FNDISkeletalMesh_InstanceData {
    /// Create an empty skeletal mesh instance state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the number of bones in the reference skeleton.
    pub fn get_num_bones(&self) -> i32 {
        self.bone_transforms.len() as i32
    }

    /// Return the number of vertices in the current LOD.
    pub fn get_num_vertices(&self) -> i32 {
        self.positions.len() as i32
    }

    /// Return the number of triangles in the current LOD.
    pub fn get_num_triangles(&self) -> i32 {
        (self.indices.len() / 3) as i32
    }

    /// Return the number of sockets.
    pub fn get_num_sockets(&self) -> i32 {
        self.sockets.len() as i32
    }

    /// Return whether a bone index is in range.
    pub fn is_valid_bone(&self, bone: i32) -> bool {
        bone >= 0 && bone < self.get_num_bones()
    }

    /// Return whether a vertex index is in range.
    pub fn is_valid_vertex(&self, vertex: i32) -> bool {
        vertex >= 0 && vertex < self.get_num_vertices()
    }

    /// Return a bone transform.
    pub fn get_bone_transform(&self, bone: i32) -> FTransform {
        self.bone_transforms
            .get(bone.max(0) as usize)
            .copied()
            .unwrap_or_else(FTransform::identity)
    }

    /// Return a bone's previous-frame transform.
    pub fn get_previous_bone_transform(&self, bone: i32) -> FTransform {
        self.previous_bone_transforms
            .get(bone.max(0) as usize)
            .copied()
            .unwrap_or_else(FTransform::identity)
    }

    /// Return the location of one bone in component space.
    pub fn get_bone_position(&self, bone: i32) -> [f32; 3] {
        let transform = self.get_bone_transform(bone);
        [
            transform.translation[0] as f32,
            transform.translation[1] as f32,
            transform.translation[2] as f32,
        ]
    }

    /// Return the velocity of one bone between frame transforms.
    pub fn get_bone_velocity(&self, bone: i32) -> [f32; 3] {
        let current = self.get_bone_position(bone);
        let previous_transform = self.get_previous_bone_transform(bone);
        let previous = [
            previous_transform.translation[0] as f32,
            previous_transform.translation[1] as f32,
            previous_transform.translation[2] as f32,
        ];
        let inverse_dt = if self.delta_seconds > 0.0 {
            1.0 / self.delta_seconds
        } else {
            0.0
        };
        [
            (current[0] - previous[0]) * inverse_dt,
            (current[1] - previous[1]) * inverse_dt,
            (current[2] - previous[2]) * inverse_dt,
        ]
    }

    /// Return one vertex position transformed by the component transform.
    pub fn get_vertex_position(&self, vertex: i32) -> [f32; 3] {
        let local = self
            .positions
            .get(vertex.max(0) as usize)
            .copied()
            .unwrap_or([0.0; 3]);
        let transformed =
            self.transform
                .position([local[0] as f64, local[1] as f64, local[2] as f64]);
        [
            transformed[0] as f32,
            transformed[1] as f32,
            transformed[2] as f32,
        ]
    }

    /// Return a vertex tangent basis transformed by the component transform.
    pub fn get_vertex_tangent_basis(&self, vertex: i32) -> [[f32; 3]; 3] {
        self.tangent_bases
            .get(vertex.max(0) as usize)
            .copied()
            .unwrap_or([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]])
    }

    /// Return one vertex color.
    pub fn get_vertex_color(&self, vertex: i32) -> [f32; 4] {
        self.colors
            .get(vertex.max(0) as usize)
            .copied()
            .unwrap_or([1.0; 4])
    }

    /// Return one vertex UV coordinate for a UV set.
    pub fn get_vertex_uv(&self, vertex: i32, uv_set: i32) -> [f32; 2] {
        self.uvs
            .get(uv_set.max(0) as usize)
            .and_then(|set| set.get(vertex.max(0) as usize))
            .copied()
            .unwrap_or([0.0; 2])
    }

    /// Return the three vertex indices of a triangle.
    pub fn get_triangle_indices(&self, triangle: i32) -> [i32; 3] {
        let base = triangle.max(0) as usize * 3;
        [
            self.indices.get(base).copied().unwrap_or(0) as i32,
            self.indices.get(base + 1).copied().unwrap_or(0) as i32,
            self.indices.get(base + 2).copied().unwrap_or(0) as i32,
        ]
    }

    /// Return the interpolated position on a triangle.
    pub fn get_triangle_position(&self, bary: [f32; 3], indices: [i32; 3]) -> [f32; 3] {
        let p0 = self.get_vertex_position(indices[0]);
        let p1 = self.get_vertex_position(indices[1]);
        let p2 = self.get_vertex_position(indices[2]);
        [
            p0[0] * bary[0] + p1[0] * bary[1] + p2[0] * bary[2],
            p0[1] * bary[0] + p1[1] * bary[1] + p2[1] * bary[2],
            p0[2] * bary[0] + p1[2] * bary[1] + p2[2] * bary[2],
        ]
    }

    /// Sample a random bone, excluding the configured excluded bone.
    pub fn random_bone(&self, rng: &mut FVectorVMRandomStream) -> i32 {
        let filtered = &self.filtered_bone_indices;
        if !filtered.is_empty() {
            let index = (rng.get_fraction() * filtered.len() as f32) as usize;
            return filtered.get(index).copied().unwrap_or(-1);
        }
        let count = self.get_num_bones();
        if count <= 0 {
            return -1;
        }
        let excluded = self.excluded_bone_index;
        let mut bone = (rng.get_fraction() * count as f32) as i32;
        if excluded >= 0 && bone >= excluded {
            bone += 1;
            if bone >= count {
                bone -= count;
            }
        }
        bone
    }

    /// Sample a random vertex index.
    pub fn random_vertex(&self, rng: &mut FVectorVMRandomStream) -> i32 {
        let count = self.get_num_vertices();
        if count <= 0 {
            return -1;
        }
        (rng.get_fraction() * count as f32) as i32
    }

    /// Sample a random triangle index.
    pub fn random_triangle(&self, rng: &mut FVectorVMRandomStream) -> i32 {
        let count = self.get_num_triangles();
        if count <= 0 {
            return -1;
        }
        (rng.get_fraction() * count as f32) as i32
    }

    /// Sample a random barycentric coordinate using two uniform values.
    pub fn random_barycentric_coord(rng: &mut FVectorVMRandomStream) -> [f32; 3] {
        let r0 = rng.get_fraction();
        let r1 = rng.get_fraction();
        let sqrt0 = r0.sqrt();
        [1.0 - sqrt0, sqrt0 * (1.0 - r1), r1 * sqrt0]
    }

    /// Return the transform of one socket.
    pub fn get_socket_transform(&self, socket: i32) -> FTransform {
        self.sockets
            .get(socket.max(0) as usize)
            .copied()
            .unwrap_or_else(FTransform::identity)
    }
}

/// CPU-side skeletal mesh data interface state.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataInterfaceSkeletalMesh {
    pub instance_data: FNDISkeletalMesh_InstanceData,
}

impl FNiagaraDataInterfaceSkeletalMesh {
    /// Create an empty skeletal mesh data interface.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the per-instance data.
    pub fn get_instance_data(&self) -> &FNDISkeletalMesh_InstanceData {
        &self.instance_data
    }

    /// Return the per-instance data mutably.
    pub fn get_instance_data_mut(&mut self) -> &mut FNDISkeletalMesh_InstanceData {
        &mut self.instance_data
    }
}
