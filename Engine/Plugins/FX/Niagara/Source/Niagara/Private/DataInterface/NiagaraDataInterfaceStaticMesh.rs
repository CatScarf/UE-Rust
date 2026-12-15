use crate::vector_vm::FVectorVMRandomStream;

/// Section descriptor used by filtered and unfiltered triangle sampling.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNDISectionInfo {
    pub first_triangle: u32,
    pub num_triangles: u32,
    pub prob: f32,
    pub alias: u32,
}

/// Tangent basis copied from the static mesh vertex buffer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNDITangentBasis {
    pub tangent_x: [f32; 3],
    pub tangent_y: [f32; 3],
    pub tangent_z: [f32; 3],
}

impl FNDITangentBasis {
    /// Return the identity tangent basis used when a vertex has no tangents.
    pub fn identity() -> Self {
        Self {
            tangent_x: [1.0, 0.0, 0.0],
            tangent_y: [0.0, 1.0, 0.0],
            tangent_z: [0.0, 0.0, 1.0],
        }
    }

    /// Validate and transform the tangent basis with an inverse-transposed matrix.
    pub fn transform_and_ensure_valid(&mut self, matrix: &[f32; 16]) {
        if vector_length_squared(self.tangent_y) <= 0.001 {
            *self = Self::identity();
        }
        self.tangent_x = transform_unit_vector(self.tangent_x, matrix);
        self.tangent_y = transform_unit_vector(self.tangent_y, matrix);
        self.tangent_z = transform_unit_vector(self.tangent_z, matrix);
    }
}

/// Alias table for area-weighted triangle or section selection.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraAreaWeightedSampler {
    pub probabilities: Vec<f32>,
    pub aliases: Vec<u32>,
}

impl FNiagaraAreaWeightedSampler {
    /// Build a Vose alias table from positive entry weights.
    pub fn new(weights: &[f32]) -> Self {
        let count = weights.len();
        if count == 0 {
            return Self::default();
        }
        let total: f32 = weights.iter().map(|weight| weight.max(0.0)).sum();
        if total <= 0.0 {
            return Self {
                probabilities: vec![1.0; count],
                aliases: (0..count as u32).collect(),
            };
        }
        let scaled: Vec<f32> = weights
            .iter()
            .map(|weight| weight.max(0.0) * count as f32 / total)
            .collect();
        let mut small = Vec::new();
        let mut large = Vec::new();
        for (index, value) in scaled.iter().enumerate() {
            if *value < 1.0 {
                small.push(index);
            } else {
                large.push(index);
            }
        }
        let mut probabilities = scaled;
        let mut aliases: Vec<u32> = (0..count as u32).collect();
        while let (Some(small_index), Some(large_index)) = (small.pop(), large.pop()) {
            probabilities[small_index] = probabilities[small_index].max(0.0);
            aliases[small_index] = large_index as u32;
            let remainder = probabilities[small_index] + probabilities[large_index] - 1.0;
            probabilities[large_index] = remainder;
            if remainder < 1.0 {
                small.push(large_index);
            } else {
                large.push(large_index);
            }
        }
        for index in small.into_iter().chain(large) {
            probabilities[index] = probabilities[index].max(1.0);
            aliases[index] = index as u32;
        }
        Self {
            probabilities,
            aliases,
        }
    }

    /// Return the number of entries in the sampler.
    pub fn get_num_entries(&self) -> usize {
        self.probabilities.len()
    }

    /// Select one entry from two uniform random values.
    pub fn get_entry_index(&self, r0: f32, r1: f32) -> usize {
        let count = self.probabilities.len();
        if count == 0 {
            return 0;
        }
        let index = ((r0.clamp(0.0, 0.999_999) * count as f32) as usize).min(count - 1);
        if r1 < self.probabilities[index] {
            index
        } else {
            self.aliases.get(index).copied().unwrap_or(0) as usize
        }
    }
}

/// CPU-side static mesh data used by the vertex and triangle sampling functions.
#[derive(Clone, Debug, Default)]
pub struct FStaticMeshCpuHelper {
    pub positions: Vec<[f32; 3]>,
    pub tangent_bases: Vec<FNDITangentBasis>,
    pub uvs: Vec<Vec<[f32; 2]>>,
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
    pub sections: Vec<FNDISectionInfo>,
    pub transform: [f32; 16],
    pub prev_transform: [f32; 16],
    pub delta_seconds: f32,
    pub area_weighted_sampler: FNiagaraAreaWeightedSampler,
    pub area_weighted_section_samplers: Vec<FNiagaraAreaWeightedSampler>,
    pub b_cpu_uniformly_distributed_sampling: bool,
    pub b_has_triangle_data: bool,
}

impl FStaticMeshCpuHelper {
    /// Create an identity-transformed empty mesh helper.
    pub fn new() -> Self {
        Self {
            transform: identity_matrix(),
            prev_transform: identity_matrix(),
            ..Self::default()
        }
    }

    /// Return the inverse delta seconds used for vertex velocity.
    pub fn get_inv_delta_seconds(&self) -> f32 {
        if self.delta_seconds > 0.0 {
            1.0 / self.delta_seconds
        } else {
            0.0
        }
    }

    /// Return the number of position vertices.
    pub fn get_num_position_vertices(&self) -> i32 {
        self.positions.len() as i32
    }

    /// Return the number of tangent vertices.
    pub fn get_num_tangent_vertices(&self) -> i32 {
        self.tangent_bases.len() as i32
    }

    /// Return the number of UV sets.
    pub fn get_num_uvs(&self) -> i32 {
        self.uvs.len() as i32
    }

    /// Return the number of UV vertices per UV set.
    pub fn get_num_uv_vertices(&self) -> i32 {
        self.uvs.first().map(Vec::len).unwrap_or(0) as i32
    }

    /// Return the number of color vertices.
    pub fn get_num_color_vertices(&self) -> i32 {
        self.colors.len() as i32
    }

    /// Return the number of triangles.
    pub fn get_num_triangles(&self) -> i32 {
        (self.indices.len() / 3) as i32
    }

    /// Return the vertex index array.
    pub fn get_index_array(&self) -> &[u32] {
        &self.indices
    }

    /// Return a local-space vertex position.
    pub fn get_local_position(&self, vertex: i32) -> [f32; 3] {
        self.positions
            .get(vertex.max(0) as usize)
            .copied()
            .unwrap_or([0.0; 3])
    }

    /// Return a transformed vertex position.
    pub fn get_position(&self, vertex: i32) -> [f32; 3] {
        transform_position(self.get_local_position(vertex), &self.transform)
    }

    /// Return a transformed vertex position at the previous transform.
    pub fn get_previous_position(&self, vertex: i32) -> [f32; 3] {
        transform_position(self.get_local_position(vertex), &self.prev_transform)
    }

    /// Return the transformed tangent basis for one vertex.
    pub fn get_tangent_basis(&self, vertex: i32) -> FNDITangentBasis {
        let mut basis = self
            .tangent_bases
            .get(vertex.max(0) as usize)
            .copied()
            .unwrap_or_else(FNDITangentBasis::identity);
        basis.transform_and_ensure_valid(&self.transform);
        basis
    }

    /// Return the interpolated tangent basis for one vertex.
    pub fn get_tangent_basis_interpolated(&self, vertex: i32, interp: f32) -> FNDITangentBasis {
        let mut current = self
            .tangent_bases
            .get(vertex.max(0) as usize)
            .copied()
            .unwrap_or_else(FNDITangentBasis::identity);
        let mut previous = current;
        current.transform_and_ensure_valid(&self.transform);
        previous.transform_and_ensure_valid(&self.prev_transform);
        FNDITangentBasis {
            tangent_x: lerp3(previous.tangent_x, current.tangent_x, interp),
            tangent_y: lerp3(previous.tangent_y, current.tangent_y, interp),
            tangent_z: lerp3(previous.tangent_z, current.tangent_z, interp),
        }
    }

    /// Return one vertex color.
    pub fn get_color(&self, vertex: i32) -> [f32; 4] {
        self.colors
            .get(vertex.max(0) as usize)
            .copied()
            .unwrap_or([1.0; 4])
    }

    /// Return one UV coordinate for a given UV set.
    pub fn get_uv(&self, vertex: i32, uv_set: i32) -> [f32; 2] {
        self.uvs
            .get(uv_set.max(0) as usize)
            .and_then(|set| set.get(vertex.max(0) as usize))
            .copied()
            .unwrap_or([0.0; 2])
    }

    /// Return a triangle's three vertex indices.
    pub fn get_triangle_indices(&self, triangle: i32) -> [i32; 3] {
        let base = triangle.max(0) as usize * 3;
        let get =
            |offset: usize| -> i32 { self.indices.get(base + offset).copied().unwrap_or(0) as i32 };
        [get(0), get(1), get(2)]
    }

    /// Return a barycentric position on a triangle.
    pub fn get_triangle_position(&self, bary: [f32; 3], indices: [i32; 3]) -> [f32; 3] {
        let p0 = self.get_position(indices[0]);
        let p1 = self.get_position(indices[1]);
        let p2 = self.get_position(indices[2]);
        [
            p0[0] * bary[0] + p1[0] * bary[1] + p2[0] * bary[2],
            p0[1] * bary[0] + p1[1] * bary[1] + p2[1] * bary[2],
            p0[2] * bary[0] + p1[2] * bary[1] + p2[2] * bary[2],
        ]
    }

    /// Return a barycentric tangent X vector on a triangle.
    pub fn get_triangle_tangent_x(&self, bary: [f32; 3], indices: [i32; 3]) -> [f32; 3] {
        let b0 = self.get_tangent_basis(indices[0]).tangent_x;
        let b1 = self.get_tangent_basis(indices[1]).tangent_x;
        let b2 = self.get_tangent_basis(indices[2]).tangent_x;
        barycentric(bary, b0, b1, b2)
    }

    /// Return a barycentric tangent Y vector on a triangle.
    pub fn get_triangle_tangent_y(&self, bary: [f32; 3], indices: [i32; 3]) -> [f32; 3] {
        let b0 = self.get_tangent_basis(indices[0]).tangent_y;
        let b1 = self.get_tangent_basis(indices[1]).tangent_y;
        let b2 = self.get_tangent_basis(indices[2]).tangent_y;
        barycentric(bary, b0, b1, b2)
    }

    /// Return a barycentric tangent Z vector on a triangle.
    pub fn get_triangle_tangent_z(&self, bary: [f32; 3], indices: [i32; 3]) -> [f32; 3] {
        let b0 = self.get_tangent_basis(indices[0]).tangent_z;
        let b1 = self.get_tangent_basis(indices[1]).tangent_z;
        let b2 = self.get_tangent_basis(indices[2]).tangent_z;
        barycentric(bary, b0, b1, b2)
    }

    /// Return a barycentric vertex color on a triangle.
    pub fn get_triangle_color(&self, bary: [f32; 3], indices: [i32; 3]) -> [f32; 4] {
        let c0 = self.get_color(indices[0]);
        let c1 = self.get_color(indices[1]);
        let c2 = self.get_color(indices[2]);
        let mut result = [0.0; 4];
        for channel in 0..4 {
            result[channel] = c0[channel] * bary[0] + c1[channel] * bary[1] + c2[channel] * bary[2];
        }
        result
    }

    /// Return a barycentric UV coordinate on a triangle.
    pub fn get_triangle_uv(&self, bary: [f32; 3], indices: [i32; 3], uv_set: i32) -> [f32; 2] {
        let uv0 = self.get_uv(indices[0], uv_set);
        let uv1 = self.get_uv(indices[1], uv_set);
        let uv2 = self.get_uv(indices[2], uv_set);
        [
            uv0[0] * bary[0] + uv1[0] * bary[1] + uv2[0] * bary[2],
            uv0[1] * bary[0] + uv1[1] * bary[1] + uv2[1] * bary[2],
        ]
    }

    /// Return whether CPU area-weighted triangle sampling is available.
    pub fn is_cpu_uniformly_distributed_sampling(&self) -> bool {
        self.b_cpu_uniformly_distributed_sampling
            && self.area_weighted_sampler.get_num_entries() > 0
    }

    /// Build area-weighted triangle and section samplers from the mesh geometry.
    pub fn build_area_weighted_samplers(&mut self) {
        let mut triangle_areas = Vec::with_capacity(self.get_num_triangles() as usize);
        for triangle in 0..self.get_num_triangles() {
            let indices = self.get_triangle_indices(triangle);
            let p0 = self.get_local_position(indices[0]);
            let p1 = self.get_local_position(indices[1]);
            let p2 = self.get_local_position(indices[2]);
            triangle_areas.push(triangle_area(p0, p1, p2));
        }
        self.area_weighted_sampler = FNiagaraAreaWeightedSampler::new(&triangle_areas);
        let section_areas: Vec<f32> = self
            .sections
            .iter()
            .map(|section| {
                let start = section.first_triangle as usize;
                let end = (start + section.num_triangles as usize).min(triangle_areas.len());
                triangle_areas
                    .get(start..end)
                    .map(|areas| areas.iter().sum())
                    .unwrap_or(0.0)
            })
            .collect();
        self.area_weighted_section_samplers =
            vec![FNiagaraAreaWeightedSampler::new(&section_areas)];
    }

    /// Sample an area-weighted triangle or fall back to a uniform triangle.
    pub fn random_uniform_triangle(&self, rng: &mut FVectorVMRandomStream) -> i32 {
        if self.is_cpu_uniformly_distributed_sampling() {
            let r1 = rng.get_fraction();
            let r0 = rng.get_fraction();
            let section = self.area_weighted_sampler.get_entry_index(r0, r1);
            let r1 = rng.get_fraction();
            let r0 = rng.get_fraction();
            if let Some(sampler) = self.area_weighted_section_samplers.first() {
                let section_triangle = sampler.get_entry_index(r0, r1);
                let first = self
                    .sections
                    .get(section)
                    .map(|info| info.first_triangle)
                    .unwrap_or(0);
                return (first + section_triangle as u32) as i32;
            }
        }
        let max_triangle = (self.get_num_triangles() - 1).max(0);
        rng.rand_range(0, max_triangle)
    }

    /// Draw a uniform triangle index without area weighting.
    pub fn random_triangle(
        &self,
        rng: &mut FVectorVMRandomStream,
        sections: &[FNDISectionInfo],
    ) -> i32 {
        if sections.is_empty() {
            return rng.rand_range(0, (self.get_num_triangles() - 1).max(0));
        }
        let section = (rng.get_fraction() * sections.len() as f32) as usize;
        let info = sections.get(section).copied().unwrap_or_default();
        let uniform = rng.get_fraction() * info.num_triangles as f32;
        info.first_triangle as i32 + uniform as i32
    }

    /// Draw a barycentric coordinate using the standard square-root mapping.
    pub fn random_barycentric_coord(rng: &mut FVectorVMRandomStream) -> [f32; 3] {
        let r0 = rng.get_fraction();
        let r1 = rng.get_fraction();
        let sqrt0 = r0.sqrt();
        [1.0 - sqrt0, sqrt0 * (1.0 - r1), r1 * sqrt0]
    }
}

impl Default for FNDITangentBasis {
    /// Create the identity tangent basis.
    fn default() -> Self {
        Self::identity()
    }
}

/// CPU data interface parameters for static mesh sampling.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataInterfaceStaticMesh {
    pub cpu_helper: FStaticMeshCpuHelper,
}

impl FNiagaraDataInterfaceStaticMesh {
    /// Create an empty static mesh data interface.
    pub fn new() -> Self {
        Self {
            cpu_helper: FStaticMeshCpuHelper::new(),
        }
    }

    /// Return the CPU mesh helper.
    pub fn get_cpu_helper(&self) -> &FStaticMeshCpuHelper {
        &self.cpu_helper
    }

    /// Return the CPU mesh helper mutably.
    pub fn get_cpu_helper_mut(&mut self) -> &mut FStaticMeshCpuHelper {
        &mut self.cpu_helper
    }
}

/// Return the 4x4 identity matrix.
fn identity_matrix() -> [f32; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

/// Transform a position by a row-vector matrix.
fn transform_position(position: [f32; 3], matrix: &[f32; 16]) -> [f32; 3] {
    [
        position[0] * matrix[0] + position[1] * matrix[4] + position[2] * matrix[8] + matrix[12],
        position[0] * matrix[1] + position[1] * matrix[5] + position[2] * matrix[9] + matrix[13],
        position[0] * matrix[2] + position[1] * matrix[6] + position[2] * matrix[10] + matrix[14],
    ]
}

/// Transform a direction by a row-vector matrix.
fn transform_unit_vector(vector: [f32; 3], matrix: &[f32; 16]) -> [f32; 3] {
    let result = [
        vector[0] * matrix[0] + vector[1] * matrix[4] + vector[2] * matrix[8],
        vector[0] * matrix[1] + vector[1] * matrix[5] + vector[2] * matrix[9],
        vector[0] * matrix[2] + vector[1] * matrix[6] + vector[2] * matrix[10],
    ];
    normalize3(result)
}

/// Return a vector's squared length.
fn vector_length_squared(vector: [f32; 3]) -> f32 {
    vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]
}

/// Normalize a three-component vector while preserving zero vectors.
fn normalize3(vector: [f32; 3]) -> [f32; 3] {
    let length = vector_length_squared(vector).sqrt();
    if length > 0.0 {
        [vector[0] / length, vector[1] / length, vector[2] / length]
    } else {
        vector
    }
}

/// Interpolate two three-component vectors.
fn lerp3(a: [f32; 3], b: [f32; 3], alpha: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * alpha,
        a[1] + (b[1] - a[1]) * alpha,
        a[2] + (b[2] - a[2]) * alpha,
    ]
}

/// Interpolate three vectors by barycentric weights.
fn barycentric(bary: [f32; 3], a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    [
        a[0] * bary[0] + b[0] * bary[1] + c[0] * bary[2],
        a[1] * bary[0] + b[1] * bary[1] + c[1] * bary[2],
        a[2] * bary[0] + b[2] * bary[1] + c[2] * bary[2],
    ]
}

/// Return the area of one triangle.
fn triangle_area(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> f32 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let cross = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];
    0.5 * vector_length_squared(cross).sqrt()
}
