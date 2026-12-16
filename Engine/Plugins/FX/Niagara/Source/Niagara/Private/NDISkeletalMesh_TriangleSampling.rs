/// Canonical function names exported by `NDISkeletalMesh_TriangleSampling.cpp`.
pub const FN_RANDOM_TRI_COORD: &str = "RandomTriCoord";
pub const FN_IS_VALID_TRI_COORD: &str = "IsValidTriCoord";
pub const FN_GET_TRIANGLE_DATA: &str = "GetTriangleData";
pub const FN_GET_TRIANGLE_INDICES: &str = "GetTriangleIndices";
pub const FN_GET_SKINNED_TRIANGLE_DATA: &str = "GetSkinnedTriangleData";
pub const FN_GET_SKINNED_TRIANGLE_DATA_WS: &str = "GetSkinnedTriangleDataWS";
pub const FN_GET_SKINNED_TRIANGLE_DATA_INTERP: &str = "GetSkinnedTriangleDataInterpolated";
pub const FN_GET_SKINNED_TRIANGLE_DATA_WS_INTERP: &str = "GetSkinnedTriangleDataWSInterpolated";
pub const FN_GET_TRI_COLOR: &str = "GetTriColor";
pub const FN_GET_TRI_UV: &str = "GetTriUV";
pub const FN_RANDOM_TRIANGLE: &str = "RandomTriangle";
pub const FN_GET_TRIANGLE_COUNT: &str = "GetTriangleCount";
pub const FN_RANDOM_FILTERED_TRIANGLE: &str = "RandomFilteredTriangle";
pub const FN_GET_FILTERED_TRIANGLE_COUNT: &str = "GetFilteredTriangleCount";
pub const FN_GET_FILTERED_TRIANGLE_AT: &str = "GetFilteredTriangle";

/// Triangle index plus barycentric coordinates matching UE `FMeshTriCoordinate`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FMeshTriCoordinate {
    pub tri: i32,
    pub bary_coord: [f32; 3],
}

/// Render section slice within a skeletal mesh index buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FSkelMeshRenderSection {
    pub base_index: u32,
    pub num_triangles: u32,
}

/// Walker alias-method sampler matching UE `FWeightedRandomSampler`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FAreaWeightedTriangleSampler {
    prob: Vec<f32>,
    alias: Vec<i32>,
    total_weight: f32,
}

impl FAreaWeightedTriangleSampler {
    /// Build an O(1) alias table from non-negative per-entry weights.
    pub fn build(weights: &[f32]) -> Self {
        let n = weights.len();
        if n == 0 {
            return Self::default();
        }
        let total_weight: f32 = weights.iter().copied().map(|w| w.max(0.0)).sum();
        if total_weight <= 0.0 {
            return Self {
                prob: vec![1.0; n],
                alias: (0..n as i32).collect(),
                total_weight: 0.0,
            };
        }

        let avg = total_weight / n as f32;
        let mut scaled: Vec<f32> = weights.iter().map(|w| w.max(0.0) / avg).collect();
        let mut small = Vec::new();
        let mut large = Vec::new();
        for (idx, &w) in scaled.iter().enumerate() {
            if w < 1.0 {
                small.push(idx);
            } else {
                large.push(idx);
            }
        }

        let mut prob = vec![1.0f32; n];
        let mut alias = vec![0i32; n];
        while let (Some(s), Some(l)) = (small.pop(), large.pop()) {
            prob[s] = scaled[s];
            alias[s] = l as i32;
            scaled[l] = (scaled[l] + scaled[s]) - 1.0;
            if scaled[l] < 1.0 {
                small.push(l);
            } else {
                large.push(l);
            }
        }
        for idx in large.into_iter().chain(small) {
            prob[idx] = 1.0;
            alias[idx] = idx as i32;
        }
        Self {
            prob,
            alias,
            total_weight,
        }
    }

    /// Return the number of entries in the alias table.
    pub fn get_num_entries(&self) -> usize {
        self.prob.len()
    }

    /// Return the sum of all entry weights used to build this sampler.
    pub fn total_weight(&self) -> f32 {
        self.total_weight
    }

    /// Sample an entry index in O(1) using two uniform random values in `[0, 1)`.
    pub fn get_entry_index(&self, r0: f32, r1: f32) -> i32 {
        let n = self.prob.len();
        if n == 0 {
            return -1;
        }
        let idx = ((r0.clamp(0.0, 0.999_999_9) * n as f32) as usize).min(n - 1);
        if r1 < self.prob[idx] {
            idx as i32
        } else {
            self.alias[idx]
        }
    }
}

/// Built sampling region storing flat index offsets (`tri * 3`) and area weights.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FSkeletalMeshSamplingRegionBuiltData {
    pub triangle_indices: Vec<u32>,
    pub area_weighted_sampler: FAreaWeightedTriangleSampler,
}

/// Evaluated surface sample returned by triangle sampling queries.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FSkelMeshTriSample {
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub normal: [f32; 3],
    pub binormal: [f32; 3],
    pub tangent: [f32; 3],
}

/// Minimal skeletal mesh surface buffer for triangle sampling queries.
#[derive(Clone, Debug, Default)]
pub struct FSkeletalMeshTriangleData {
    pub indices: Vec<u32>,
    pub bind_positions: Vec<[f32; 3]>,
    pub bind_normals: Vec<[f32; 3]>,
    pub bind_tangents: Vec<[f32; 3]>,
    pub curr_positions: Vec<[f32; 3]>,
    pub prev_positions: Vec<[f32; 3]>,
    pub colors: Vec<[f32; 4]>,
    pub uv_sets: Vec<Vec<[f32; 2]>>,
    pub sections: Vec<FSkelMeshRenderSection>,
    pub whole_mesh_sampler: FAreaWeightedTriangleSampler,
    pub regions: Vec<FSkeletalMeshSamplingRegionBuiltData>,
    pub region_area_sampler: FAreaWeightedTriangleSampler,
}

impl FSkeletalMeshTriangleData {
    /// Rebuild whole-mesh and per-region area-weighted triangle alias tables.
    pub fn build_area_samplers(&mut self) {
        let num_tris = self.get_triangle_count();
        let mut weights = Vec::with_capacity(num_tris);
        for tri in 0..num_tris {
            weights.push(self.triangle_area(tri));
        }
        self.whole_mesh_sampler = FAreaWeightedTriangleSampler::build(&weights);

        let mut region_totals = Vec::with_capacity(self.regions.len());
        for region in &mut self.regions {
            let reg_weights: Vec<f32> = region
                .triangle_indices
                .iter()
                .map(|&idx| weights.get((idx / 3) as usize).copied().unwrap_or(0.0))
                .collect();
            region.area_weighted_sampler = FAreaWeightedTriangleSampler::build(&reg_weights);
            region_totals.push(region.area_weighted_sampler.total_weight());
        }
        self.region_area_sampler = FAreaWeightedTriangleSampler::build(&region_totals);
    }

    /// Compute the surface area of triangle `tri` in bind pose.
    pub fn triangle_area(&self, tri: usize) -> f32 {
        let Some([i0, i1, i2]) = self.get_triangle_indices(tri as i32) else {
            return 0.0;
        };
        let p0 = self
            .bind_positions
            .get(i0 as usize)
            .copied()
            .unwrap_or([0.0; 3]);
        let p1 = self
            .bind_positions
            .get(i1 as usize)
            .copied()
            .unwrap_or([0.0; 3]);
        let p2 = self
            .bind_positions
            .get(i2 as usize)
            .copied()
            .unwrap_or([0.0; 3]);
        let e1 = sub3(p1, p0);
        let e2 = sub3(p2, p0);
        0.5 * len3(cross3(e1, e2))
    }

    /// Return the total triangle count in the index buffer.
    pub fn get_triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Check whether `coord.tri` refers to a valid triangle in the index buffer.
    pub fn is_valid_tri_coord(&self, coord: FMeshTriCoordinate) -> bool {
        coord.tri >= 0 && ((coord.tri as usize) * 3 + 2) < self.indices.len()
    }

    /// Fetch the three vertex indices `(i0, i1, i2)` for `triangle_index`.
    pub fn get_triangle_indices(&self, triangle_index: i32) -> Option<[u32; 3]> {
        if triangle_index < 0 {
            return None;
        }
        let base = (triangle_index as usize) * 3;
        if base + 2 >= self.indices.len() {
            return None;
        }
        Some([
            self.indices[base],
            self.indices[base + 1],
            self.indices[base + 2],
        ])
    }

    /// Generate uniform-density barycentric coordinates from two uniform values in `[0, 1]`.
    pub fn random_barycentric_coord(r0: f32, r1: f32) -> [f32; 3] {
        let su = r0.clamp(0.0, 1.0).sqrt();
        let v = r1.clamp(0.0, 1.0);
        [1.0 - su, su * (1.0 - v), su * v]
    }

    /// Sample a whole-mesh triangle coordinate with optional area weighting.
    pub fn random_triangle(
        &self,
        b_area_weighted: bool,
        r0: f32,
        r1: f32,
        rb0: f32,
        rb1: f32,
    ) -> FMeshTriCoordinate {
        let num_tris = self.get_triangle_count();
        if num_tris == 0 {
            return FMeshTriCoordinate {
                tri: -1,
                bary_coord: [0.0; 3],
            };
        }
        let tri = if b_area_weighted && self.whole_mesh_sampler.get_num_entries() > 0 {
            self.whole_mesh_sampler.get_entry_index(r0, r1)
        } else {
            ((r0.clamp(0.0, 0.999_999_9) * num_tris as f32) as i32).min(num_tris as i32 - 1)
        };
        FMeshTriCoordinate {
            tri,
            bary_coord: Self::random_barycentric_coord(rb0, rb1),
        }
    }
}

/// Uniform random draws in `[0, 1)` used for filtered region/triangle/barycentric sampling.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FSkeletalMeshRandomDraws {
    pub region_r0: f32,
    pub region_r1: f32,
    pub tri_r0: f32,
    pub tri_r1: f32,
    pub bary_r0: f32,
    pub bary_r1: f32,
}

impl FSkeletalMeshTriangleData {
    /// Sample a filtered triangle across configured regions with optional area weighting.
    pub fn random_filtered_triangle(
        &self,
        b_area_weighted: bool,
        draws: FSkeletalMeshRandomDraws,
    ) -> FMeshTriCoordinate {
        if self.regions.is_empty() {
            return FMeshTriCoordinate {
                tri: -1,
                bary_coord: [0.0; 3],
            };
        }
        let region_idx = if self.regions.len() == 1 {
            0usize
        } else if b_area_weighted && self.region_area_sampler.get_num_entries() > 0 {
            self.region_area_sampler
                .get_entry_index(draws.region_r0, draws.region_r1)
                .max(0) as usize
        } else {
            ((draws.region_r0.clamp(0.0, 0.999_999_9) * self.regions.len() as f32) as usize)
                .min(self.regions.len() - 1)
        };
        let region = &self.regions[region_idx];
        if region.triangle_indices.is_empty() {
            return FMeshTriCoordinate {
                tri: -1,
                bary_coord: [0.0; 3],
            };
        }
        let local_idx = if b_area_weighted && region.area_weighted_sampler.get_num_entries() > 0 {
            region
                .area_weighted_sampler
                .get_entry_index(draws.tri_r0, draws.tri_r1)
                .max(0) as usize
        } else {
            ((draws.tri_r0.clamp(0.0, 0.999_999_9) * region.triangle_indices.len() as f32) as usize)
                .min(region.triangle_indices.len() - 1)
        };
        let tri = (region.triangle_indices[local_idx] / 3) as i32;
        FMeshTriCoordinate {
            tri,
            bary_coord: Self::random_barycentric_coord(draws.bary_r0, draws.bary_r1),
        }
    }
}

impl FSkeletalMeshTriangleData {
    /// Return the total count of triangles across all filtered regions.
    pub fn get_filtered_triangle_count(&self) -> usize {
        self.regions.iter().map(|r| r.triangle_indices.len()).sum()
    }

    /// Fetch the triangle index at `filtered_index` across filtered regions.
    pub fn get_filtered_triangle_at(&self, filtered_index: usize) -> i32 {
        let mut rem = filtered_index;
        for region in &self.regions {
            if rem < region.triangle_indices.len() {
                return (region.triangle_indices[rem] / 3) as i32;
            }
            rem -= region.triangle_indices.len();
        }
        -1
    }

    /// Evaluate bind-pose position, normal, tangent, and binormal at `coord`.
    pub fn get_triangle_data(&self, coord: FMeshTriCoordinate) -> FSkelMeshTriSample {
        let Some([i0, i1, i2]) = self.get_triangle_indices(coord.tri) else {
            return FSkelMeshTriSample::default();
        };
        let pos = bary_lerp3(&self.bind_positions, [i0, i1, i2], coord.bary_coord);
        let normal = normalize3(bary_lerp3(
            &self.bind_normals,
            [i0, i1, i2],
            coord.bary_coord,
        ));
        let tangent = normalize3(bary_lerp3(
            &self.bind_tangents,
            [i0, i1, i2],
            coord.bary_coord,
        ));
        let binormal = normalize3(cross3(normal, tangent));
        FSkelMeshTriSample {
            position: pos,
            velocity: [0.0; 3],
            normal,
            binormal,
            tangent,
        }
    }

    /// Evaluate skinned triangle position, velocity, and tangent frame interpolated by `interp`.
    pub fn get_skinned_triangle_data_interpolated(
        &self,
        coord: FMeshTriCoordinate,
        interp: f32,
        inv_delta_time: f32,
    ) -> FSkelMeshTriSample {
        let Some([i0, i1, i2]) = self.get_triangle_indices(coord.tri) else {
            return FSkelMeshTriSample::default();
        };
        let curr_src = if self.curr_positions.len() == self.bind_positions.len() {
            &self.curr_positions
        } else {
            &self.bind_positions
        };
        let prev_src = if self.prev_positions.len() == self.bind_positions.len() {
            &self.prev_positions
        } else {
            curr_src
        };
        let p_curr = bary_lerp3(curr_src, [i0, i1, i2], coord.bary_coord);
        let p_prev = bary_lerp3(prev_src, [i0, i1, i2], coord.bary_coord);
        let t = interp.clamp(0.0, 1.0);
        let position = [
            p_prev[0] + (p_curr[0] - p_prev[0]) * t,
            p_prev[1] + (p_curr[1] - p_prev[1]) * t,
            p_prev[2] + (p_curr[2] - p_prev[2]) * t,
        ];
        let velocity = [
            (p_curr[0] - p_prev[0]) * inv_delta_time,
            (p_curr[1] - p_prev[1]) * inv_delta_time,
            (p_curr[2] - p_prev[2]) * inv_delta_time,
        ];
        let normal = normalize3(bary_lerp3(
            &self.bind_normals,
            [i0, i1, i2],
            coord.bary_coord,
        ));
        let tangent = normalize3(bary_lerp3(
            &self.bind_tangents,
            [i0, i1, i2],
            coord.bary_coord,
        ));
        let binormal = normalize3(cross3(normal, tangent));
        FSkelMeshTriSample {
            position,
            velocity,
            normal,
            binormal,
            tangent,
        }
    }

    /// Interpolate vertex RGBA color at `coord`, defaulting to opaque white when absent.
    pub fn get_tri_color(&self, coord: FMeshTriCoordinate) -> [f32; 4] {
        let Some([i0, i1, i2]) = self.get_triangle_indices(coord.tri) else {
            return [1.0, 1.0, 1.0, 1.0];
        };
        if self.colors.is_empty() {
            return [1.0, 1.0, 1.0, 1.0];
        }
        let c0 = self.colors.get(i0 as usize).copied().unwrap_or([1.0; 4]);
        let c1 = self.colors.get(i1 as usize).copied().unwrap_or([1.0; 4]);
        let c2 = self.colors.get(i2 as usize).copied().unwrap_or([1.0; 4]);
        let b = coord.bary_coord;
        [
            c0[0] * b[0] + c1[0] * b[1] + c2[0] * b[2],
            c0[1] * b[0] + c1[1] * b[1] + c2[1] * b[2],
            c0[2] * b[0] + c1[2] * b[1] + c2[2] * b[2],
            c0[3] * b[0] + c1[3] * b[1] + c2[3] * b[2],
        ]
    }

    /// Interpolate UV coordinates from `uv_set` at `coord`.
    pub fn get_tri_uv(&self, coord: FMeshTriCoordinate, uv_set: usize) -> [f32; 2] {
        let Some([i0, i1, i2]) = self.get_triangle_indices(coord.tri) else {
            return [0.0, 0.0];
        };
        let Some(uvs) = self.uv_sets.get(uv_set) else {
            return [0.0, 0.0];
        };
        let u0 = uvs.get(i0 as usize).copied().unwrap_or([0.0; 2]);
        let u1 = uvs.get(i1 as usize).copied().unwrap_or([0.0; 2]);
        let u2 = uvs.get(i2 as usize).copied().unwrap_or([0.0; 2]);
        let b = coord.bary_coord;
        [
            u0[0] * b[0] + u1[0] * b[1] + u2[0] * b[2],
            u0[1] * b[0] + u1[1] * b[1] + u2[1] * b[2],
        ]
    }
}

/// Interpolate a 3D attribute across three vertex indices using barycentric weights.
fn bary_lerp3(data: &[[f32; 3]], idx: [u32; 3], b: [f32; 3]) -> [f32; 3] {
    let v0 = data.get(idx[0] as usize).copied().unwrap_or([0.0; 3]);
    let v1 = data.get(idx[1] as usize).copied().unwrap_or([0.0; 3]);
    let v2 = data.get(idx[2] as usize).copied().unwrap_or([0.0; 3]);
    [
        v0[0] * b[0] + v1[0] * b[1] + v2[0] * b[2],
        v0[1] * b[0] + v1[1] * b[1] + v2[1] * b[2],
        v0[2] * b[0] + v1[2] * b[1] + v2[2] * b[2],
    ]
}

/// Subtract two 3D vectors.
fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Compute the 3D cross product `a x b`.
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Compute the Euclidean length of a 3D vector.
fn len3(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// Normalize a 3D vector, returning `[0, 0, 1]` for degenerate zero-length inputs.
fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let l = len3(v);
    if l > 1e-8 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}
