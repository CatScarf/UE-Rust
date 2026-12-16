/// Canonical function names exported by `NDISkeletalMesh_VertexSampling.cpp`.
pub const FN_GET_VERTEX_DATA: &str = "GetVertexData";
pub const FN_GET_SKINNED_VERTEX_DATA: &str = "GetSkinnedVertexData";
pub const FN_GET_SKINNED_VERTEX_DATA_WS: &str = "GetSkinnedVertexDataWS";
pub const FN_GET_SKINNED_VERTEX_DATA_INTERP: &str = "GetSkinnedVertexDataInterpolated";
pub const FN_GET_SKINNED_VERTEX_DATA_INTERP_WS: &str = "GetSkinnedVertexDataInterpolatedWS";
pub const FN_GET_VERTEX_COLOR: &str = "GetVertexColor";
pub const FN_GET_VERTEX_UV: &str = "GetVertexUV";
pub const FN_IS_VALID_VERTEX: &str = "IsValidVertex";
pub const FN_RANDOM_VERTEX: &str = "RandomVertex";
pub const FN_GET_VERTEX_COUNT: &str = "GetVertexCount";
pub const FN_IS_VALID_FILTERED_VERTEX: &str = "IsValidFilteredVertex";
pub const FN_RANDOM_FILTERED_VERTEX: &str = "RandomFilteredVertex";
pub const FN_GET_FILTERED_VERTEX_COUNT: &str = "GetFilteredVertexCount";
pub const FN_GET_FILTERED_VERTEX_AT: &str = "GetFilteredVertex";

/// Four-bone skinning influence record for one skeletal mesh vertex.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSkelMeshVertexInfluence {
    pub bone_indices: [u16; 4],
    pub bone_weights: [f32; 4],
}

impl Default for FSkelMeshVertexInfluence {
    /// Construct a rigid influence bound 100% to bone 0.
    fn default() -> Self {
        Self {
            bone_indices: [0, 0, 0, 0],
            bone_weights: [1.0, 0.0, 0.0, 0.0],
        }
    }
}

/// Bind-pose skeletal mesh vertex with tangent basis, color, UVs, and skin weights.
#[derive(Clone, Debug, PartialEq)]
pub struct FSkelMeshVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 3],
    pub binormal_sign: f32,
    pub color: [f32; 4],
    pub uvs: Vec<[f32; 2]>,
    pub influence: FSkelMeshVertexInfluence,
}

impl Default for FSkelMeshVertex {
    /// Construct a default origin vertex with +Z normal and opaque white color.
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            tangent: [1.0, 0.0, 0.0],
            binormal_sign: 1.0,
            color: [1.0, 1.0, 1.0, 1.0],
            uvs: Vec::new(),
            influence: FSkelMeshVertexInfluence::default(),
        }
    }
}

/// Evaluated vertex position, velocity, and orthonormal tangent basis.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FSkelMeshVertexSample {
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub normal: [f32; 3],
    pub binormal: [f32; 3],
    pub tangent: [f32; 3],
}

/// Vertex sampler with linear-blend skinning matching `NDISkeletalMesh_VertexSampling.cpp`.
#[derive(Clone, Debug, Default)]
pub struct FSkeletalMeshVertexSampler {
    pub vertices: Vec<FSkelMeshVertex>,
    pub filtered_vertices: Vec<u32>,
    pub curr_bone_matrices: Vec<[[f32; 4]; 4]>,
    pub prev_bone_matrices: Vec<[[f32; 4]; 4]>,
}

impl FSkeletalMeshVertexSampler {
    /// Return whether `vertex_index` is valid for this LOD vertex buffer.
    pub fn is_valid_vertex(&self, vertex_index: i32) -> bool {
        vertex_index >= 0 && (vertex_index as usize) < self.vertices.len()
    }

    /// Return the total vertex count.
    pub fn get_vertex_count(&self) -> i32 {
        self.vertices.len() as i32
    }

    /// Pick a uniform random vertex index, or `-1` when the mesh has no vertices.
    pub fn random_vertex(&self, rand01: f32) -> i32 {
        if self.vertices.is_empty() {
            return -1;
        }
        let max_idx = (self.vertices.len() - 1) as i32;
        ((rand01.clamp(0.0, 0.999_999_9) * self.vertices.len() as f32) as i32).min(max_idx)
    }

    /// Return whether `filtered_index` is valid for the filtered vertex table.
    pub fn is_valid_filtered_vertex(&self, filtered_index: i32) -> bool {
        filtered_index >= 0 && (filtered_index as usize) < self.filtered_vertices.len()
    }

    /// Return the filtered vertex count.
    pub fn get_filtered_vertex_count(&self) -> i32 {
        self.filtered_vertices.len() as i32
    }

    /// Return the vertex index at clamped `filtered_index`, or `-1` if no filtered vertices exist.
    pub fn get_filtered_vertex_at(&self, filtered_index: i32) -> i32 {
        if self.filtered_vertices.is_empty() {
            return -1;
        }
        let clamped = filtered_index.clamp(0, (self.filtered_vertices.len() - 1) as i32) as usize;
        self.filtered_vertices[clamped] as i32
    }

    /// Pick a uniform random vertex index from the filtered vertex list.
    pub fn random_filtered_vertex(&self, rand01: f32) -> i32 {
        if self.filtered_vertices.is_empty() {
            return -1;
        }
        let idx = ((rand01.clamp(0.0, 0.999_999_9) * self.filtered_vertices.len() as f32) as usize)
            .min(self.filtered_vertices.len() - 1);
        self.filtered_vertices[idx] as i32
    }

    /// Return bind-pose vertex position and tangent basis.
    pub fn get_vertex_data(&self, vertex_index: i32) -> FSkelMeshVertexSample {
        if !self.is_valid_vertex(vertex_index) {
            return FSkelMeshVertexSample::default();
        }
        let v = &self.vertices[vertex_index as usize];
        let n = normalize3(v.normal);
        let t = normalize3(v.tangent);
        let b = scale3(normalize3(cross3(n, t)), v.binormal_sign);
        FSkelMeshVertexSample {
            position: v.position,
            velocity: [0.0; 3],
            normal: n,
            binormal: b,
            tangent: t,
        }
    }

    /// Evaluate linear-blend-skinned vertex position, velocity, and tangent frame with interpolation.
    pub fn get_skinned_vertex_data_interpolated(
        &self,
        vertex_index: i32,
        interp: f32,
        inv_delta_time: f32,
    ) -> FSkelMeshVertexSample {
        if !self.is_valid_vertex(vertex_index) {
            return FSkelMeshVertexSample::default();
        }
        let v = &self.vertices[vertex_index as usize];
        let (curr_pos, curr_n, curr_t) = skin_vertex(v, &self.curr_bone_matrices);
        let prev_mats = if self.prev_bone_matrices.len() == self.curr_bone_matrices.len() {
            &self.prev_bone_matrices
        } else {
            &self.curr_bone_matrices
        };
        let (prev_pos, prev_n, prev_t) = skin_vertex(v, prev_mats);

        let a = interp.clamp(0.0, 1.0);
        let position = lerp3(prev_pos, curr_pos, a);
        let velocity = [
            (curr_pos[0] - prev_pos[0]) * inv_delta_time,
            (curr_pos[1] - prev_pos[1]) * inv_delta_time,
            (curr_pos[2] - prev_pos[2]) * inv_delta_time,
        ];
        let normal = normalize3(lerp3(prev_n, curr_n, a));
        let tangent = normalize3(lerp3(prev_t, curr_t, a));
        let binormal = scale3(normalize3(cross3(normal, tangent)), v.binormal_sign);
        FSkelMeshVertexSample {
            position,
            velocity,
            normal,
            binormal,
            tangent,
        }
    }

    /// Return the vertex RGBA color, defaulting to opaque white if out of range.
    pub fn get_vertex_color(&self, vertex_index: i32) -> [f32; 4] {
        if !self.is_valid_vertex(vertex_index) {
            return [1.0, 1.0, 1.0, 1.0];
        }
        self.vertices[vertex_index as usize].color
    }

    /// Return the vertex UV coordinate for `uv_set`, defaulting to `(0, 0)`.
    pub fn get_vertex_uv(&self, vertex_index: i32, uv_set: usize) -> [f32; 2] {
        if !self.is_valid_vertex(vertex_index) {
            return [0.0, 0.0];
        }
        self.vertices[vertex_index as usize]
            .uvs
            .get(uv_set)
            .copied()
            .unwrap_or([0.0, 0.0])
    }
}

/// Apply 4-bone linear blend skinning to a vertex position, normal, and tangent.
fn skin_vertex(
    v: &FSkelMeshVertex,
    bone_matrices: &[[[f32; 4]; 4]],
) -> ([f32; 3], [f32; 3], [f32; 3]) {
    if bone_matrices.is_empty() {
        return (v.position, v.normal, v.tangent);
    }
    let mut pos = [0.0f32; 3];
    let mut norm = [0.0f32; 3];
    let mut tang = [0.0f32; 3];
    let mut weight_sum = 0.0f32;

    for (&bone_idx, &w) in v
        .influence
        .bone_indices
        .iter()
        .zip(v.influence.bone_weights.iter())
    {
        if w <= 0.0 {
            continue;
        }
        let Some(m) = bone_matrices.get(bone_idx as usize) else {
            continue;
        };
        let tp = transform_point(v.position, m);
        let tn = transform_vector(v.normal, m);
        let tt = transform_vector(v.tangent, m);
        for c in 0..3 {
            pos[c] += tp[c] * w;
            norm[c] += tn[c] * w;
            tang[c] += tt[c] * w;
        }
        weight_sum += w;
    }

    if weight_sum <= 1e-6 {
        return (v.position, v.normal, v.tangent);
    }
    let inv = 1.0 / weight_sum;
    (
        scale3(pos, inv),
        normalize3(scale3(norm, inv)),
        normalize3(scale3(tang, inv)),
    )
}

/// Transform a 3D point `(x, y, z, 1)` by a row-major 4x4 matrix.
fn transform_point(p: [f32; 3], m: &[[f32; 4]; 4]) -> [f32; 3] {
    [
        p[0] * m[0][0] + p[1] * m[1][0] + p[2] * m[2][0] + m[3][0],
        p[0] * m[0][1] + p[1] * m[1][1] + p[2] * m[2][1] + m[3][1],
        p[0] * m[0][2] + p[1] * m[1][2] + p[2] * m[2][2] + m[3][2],
    ]
}

/// Transform a 3D direction `(x, y, z, 0)` by a row-major 4x4 matrix.
fn transform_vector(v: [f32; 3], m: &[[f32; 4]; 4]) -> [f32; 3] {
    [
        v[0] * m[0][0] + v[1] * m[1][0] + v[2] * m[2][0],
        v[0] * m[0][1] + v[1] * m[1][1] + v[2] * m[2][1],
        v[0] * m[0][2] + v[1] * m[1][2] + v[2] * m[2][2],
    ]
}

/// Linearly interpolate two 3D vectors.
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Scale a 3D vector by scalar `s`.
fn scale3(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

/// Compute the 3D cross product `a x b`.
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Normalize a 3D vector, returning `[0, 0, 1]` for zero-length inputs.
fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-8 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}
