//! Contour-minimization triangle-mesh intersection resolution matching UE 6 `FPBDTriangleMeshIntersections`.

use ue_core::transform::FVector;

const SMALL_NUMBER: f64 = 1e-8;
const DEFAULT_MAX_DELTA: f64 = 0.01;
const REGULARIZE_EPSILON_SQ: f64 = 1.0;

/// Compute the dot product of two 3D vectors.
fn dot(a: FVector, b: FVector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Compute the cross product of two 3D vectors.
fn cross(a: FVector, b: FVector) -> FVector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Subtract two 3D vectors component-wise.
fn sub(a: FVector, b: FVector) -> FVector {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Add two 3D vectors component-wise.
fn add(a: FVector, b: FVector) -> FVector {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Scale a 3D vector by a scalar.
fn scale(v: FVector, s: f64) -> FVector {
    [v[0] * s, v[1] * s, v[2] * s]
}

/// Euclidean norm of a 3D vector.
fn length(v: FVector) -> f64 {
    dot(v, v).sqrt()
}

/// Global Intersection Analysis (GIA) contour color bitmask matching UE 6 `FGIAColor`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FGIAColor {
    pub contour_index_bits: i32,
    pub color_bits: i32,
}

impl FGIAColor {
    pub const LOOP_CONTOUR_INDEX: u32 = 0;
    pub const LOOP_BITS: i32 = 1 << Self::LOOP_CONTOUR_INDEX;
    pub const NON_LOOP_MASK: i32 = !Self::LOOP_BITS;
    pub const BOUNDARY_CONTOUR_INDEX: u32 = 0;

    /// Assign contour bit `contour_index` (`< 32`) as color A (`false`) or color B (`true`).
    pub fn set_contour_color(&mut self, contour_index: u32, is_color_b: bool) {
        if contour_index >= 32 {
            return;
        }
        let mask = 1i32.wrapping_shl(contour_index);
        self.contour_index_bits |= mask;
        if is_color_b {
            self.color_bits |= mask;
        } else {
            self.color_bits &= !mask;
        }
    }

    /// Return whether a color bit has been assigned for `contour_index`.
    pub fn has_contour_color_set(&self, contour_index: u32) -> bool {
        if contour_index >= 32 {
            return false;
        }
        (self.contour_index_bits & 1i32.wrapping_shl(contour_index)) != 0
    }

    /// Mark this region as a self-intersecting pinch loop.
    pub fn set_loop(&mut self) {
        self.set_contour_color(Self::LOOP_CONTOUR_INDEX, true);
    }

    /// Return whether this region belongs to a self-intersecting loop contour.
    pub fn is_loop(&self) -> bool {
        (self.contour_index_bits & Self::LOOP_BITS) != 0 && (self.color_bits & Self::LOOP_BITS) != 0
    }

    /// Mark this region as touching an open cloth boundary contour.
    pub fn set_boundary(&mut self) {
        self.set_contour_color(Self::BOUNDARY_CONTOUR_INDEX, false);
    }

    /// Return whether this region is tagged as a boundary contour.
    pub fn is_boundary(&self) -> bool {
        (self.contour_index_bits & Self::LOOP_BITS) != 0 && (self.color_bits & Self::LOOP_BITS) == 0
    }

    /// Return true when two GIA colors are opposite sides of any shared non-loop contour.
    pub fn should_flip_normal(color0: Self, color1: Self) -> bool {
        let shared = color0.contour_index_bits & color1.contour_index_bits & Self::NON_LOOP_MASK;
        let flipped = color0.color_bits ^ color1.color_bits;
        (flipped & shared) != 0
    }
}

/// Classification of an intersection contour matching UE 6 `FPBDTriangleMeshCollisions::FContourType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EContourType {
    Open,
    Loop,
    BoundaryClosed,
    BoundaryOpen,
    Contour0,
    Contour1,
}

/// Edge-face piercing record carrying contour-minimization gradients matching UE 6.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FContourMinimizationIntersection {
    pub edge_vertices: [usize; 2],
    pub face_vertices: [usize; 3],
    pub local_gradient_vector: FVector,
    pub global_gradient_vector: FVector,
}

/// Test strict interior intersection of segment `(e0, e1)` with triangle `(v0, v1, v2)`.
pub fn segment_triangle_intersection(
    e0: FVector,
    e1: FVector,
    v0: FVector,
    v1: FVector,
    v2: FVector,
) -> Option<(f64, f64, f64)> {
    let dir = sub(e1, e0);
    let edge1 = sub(v1, v0);
    let edge2 = sub(v2, v0);
    let pvec = cross(dir, edge2);
    let det = dot(edge1, pvec);
    if det.abs() <= SMALL_NUMBER {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = sub(e0, v0);
    let u = dot(tvec, pvec) * inv_det;
    if !(SMALL_NUMBER..=(1.0 - SMALL_NUMBER)).contains(&u) {
        return None;
    }
    let qvec = cross(tvec, edge1);
    let v = dot(dir, qvec) * inv_det;
    if v < SMALL_NUMBER || (u + v) > (1.0 - SMALL_NUMBER) {
        return None;
    }
    let t = dot(edge2, qvec) * inv_det;
    if !(SMALL_NUMBER..=(1.0 - SMALL_NUMBER)).contains(&t) {
        return None;
    }
    Some((t, u, v))
}

/// Detect all non-adjacent edge-triangle piercings and compute contour-minimization gradients.
pub fn detect_contour_intersections(
    positions: &[FVector],
    triangles: &[[usize; 3]],
) -> Vec<FContourMinimizationIntersection> {
    let mut intersections = Vec::new();
    let mut unique_edges: Vec<([usize; 2], usize)> = Vec::new();
    for (tri_idx, tri) in triangles.iter().enumerate() {
        let edges = [[tri[0], tri[1]], [tri[1], tri[2]], [tri[2], tri[0]]];
        for [a, b] in edges {
            let key = if a < b { [a, b] } else { [b, a] };
            if !unique_edges.iter().any(|(e, _)| *e == key) {
                unique_edges.push((key, tri_idx));
            }
        }
    }

    for (edge, owner_tri_idx) in unique_edges {
        let e0 = positions[edge[0]];
        let e1 = positions[edge[1]];
        let owner_tri = triangles[owner_tri_idx];
        let owner_n = cross(
            sub(positions[owner_tri[1]], positions[owner_tri[0]]),
            sub(positions[owner_tri[2]], positions[owner_tri[0]]),
        );

        for tri in triangles {
            if tri.contains(&edge[0]) || tri.contains(&edge[1]) {
                continue;
            }
            let v0 = positions[tri[0]];
            let v1 = positions[tri[1]];
            let v2 = positions[tri[2]];
            if let Some((t, _u, _v)) = segment_triangle_intersection(e0, e1, v0, v1, v2) {
                let face_n_raw = cross(sub(v1, v0), sub(v2, v0));
                let face_n_len = length(face_n_raw);
                if face_n_len <= SMALL_NUMBER {
                    continue;
                }
                let face_n = scale(face_n_raw, 1.0 / face_n_len);
                let edge_dir = sub(e1, e0);
                // Contour tangent lies along n_owner x n_face; local gradient pushes edge out along face normal.
                let contour_dir = cross(owner_n, face_n);
                let contour_len = length(contour_dir);
                let edge_push_sign = if dot(edge_dir, face_n) >= 0.0 {
                    if t < 0.5 { 1.0 } else { -1.0 }
                } else if t < 0.5 {
                    -1.0
                } else {
                    1.0
                };
                let weight = (0.5 - (t - 0.5).abs()).max(0.05) * (1.0 + contour_len.min(1.0));
                let local_grad = scale(face_n, edge_push_sign * weight);
                intersections.push(FContourMinimizationIntersection {
                    edge_vertices: edge,
                    face_vertices: *tri,
                    local_gradient_vector: local_grad,
                    global_gradient_vector: local_grad,
                });
            }
        }
    }

    // Aggregate global contour gradients per vertex to mirror UE 6 contour-wide gradient smoothing.
    let mut accum = vec![[0.0; 3]; positions.len()];
    let mut counts = vec![0usize; positions.len()];
    for hit in &intersections {
        for &v in &hit.edge_vertices {
            accum[v] = add(accum[v], hit.local_gradient_vector);
            counts[v] += 1;
        }
    }
    for hit in &mut intersections {
        let mut g = [0.0; 3];
        let mut c = 0usize;
        for &v in &hit.edge_vertices {
            g = add(g, accum[v]);
            c += counts[v];
        }
        if c > 0 {
            hit.global_gradient_vector = scale(g, 1.0 / (c as f64));
        }
    }
    intersections
}

/// Contour-minimization intersection resolver matching UE 6 `Chaos::Softs::FPBDTriangleMeshIntersections`.
#[derive(Clone, Debug)]
pub struct FPBDTriangleMeshIntersections {
    pub offset: usize,
    pub num_particles: usize,
    pub max_delta: f64,
    pub regularize_epsilon_sq: f64,
}

impl FPBDTriangleMeshIntersections {
    /// Construct a contour-minimization intersection resolver with UE 6 default `MaxDelta = 0.01`.
    pub fn new(offset: usize, num_particles: usize) -> Self {
        Self {
            offset,
            num_particles,
            max_delta: DEFAULT_MAX_DELTA,
            regularize_epsilon_sq: REGULARIZE_EPSILON_SQ,
        }
    }

    /// Compute the regularized positional delta matching UE 6 `GetDelta`.
    pub fn compute_delta(&self, intersection: &FContourMinimizationIntersection) -> FVector {
        let g = intersection.global_gradient_vector;
        let grad_len = length(g);
        if grad_len <= SMALL_NUMBER {
            return [0.0; 3];
        }
        let grad_dir = scale(g, 1.0 / grad_len);
        let factor =
            self.max_delta * grad_len / (grad_len * grad_len + self.regularize_epsilon_sq).sqrt();
        scale(grad_dir, factor)
    }

    /// Apply contour-minimization untangling deltas to dynamic edge and face particles.
    pub fn apply(
        &self,
        positions: &mut [FVector],
        inv_masses: &[f64],
        intersections: &[FContourMinimizationIntersection],
    ) {
        for intersection in intersections {
            let delta = self.compute_delta(intersection);
            for &ev in &intersection.edge_vertices {
                if ev < positions.len() && ev < inv_masses.len() && inv_masses[ev] > 0.0 {
                    positions[ev] = add(positions[ev], delta);
                }
            }
            for &fv in &intersection.face_vertices {
                if fv < positions.len() && fv < inv_masses.len() && inv_masses[fv] > 0.0 {
                    positions[fv] = sub(positions[fv], delta);
                }
            }
        }
    }
}
