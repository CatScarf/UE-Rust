//! Concavity-guided 3D convex decomposition and negative-space-aware merging matching UE 6 `FConvexDecomposition3`.

use crate::convex_hull3::FConvexHull3d;
use crate::dynamic_mesh3::FDynamicMesh3;
use crate::index_util::FIndex3i;
use crate::math_util::FMathd;

const SMALL_NUMBER: f64 = 1e-10;

/// Single protective negative-space sphere matching UE 6 `FSphereCovering` entries.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FNegativeSpaceSphere {
    pub center: [f64; 3],
    pub radius: f64,
}

/// Collection of spheres protecting concave pockets during hull splitting and merging.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FSphereCovering {
    pub spheres: Vec<FNegativeSpaceSphere>,
}

impl FSphereCovering {
    /// Add a negative-space sphere with positive radius.
    pub fn add_sphere(&mut self, center: [f64; 3], radius: f64) {
        if radius > SMALL_NUMBER {
            self.spheres.push(FNegativeSpaceSphere { center, radius });
        }
    }
}

/// Splitting and merging parameters matching UE 6 `FConvexDecomposition3`.
#[derive(Debug, Clone, PartialEq)]
pub struct FConvexDecompositionSettings {
    pub max_hulls: usize,
    pub max_splits: usize,
    pub error_tolerance: f64,
    pub min_part_thickness: f64,
    pub candidate_planes_per_axis: usize,
    pub negative_space: FSphereCovering,
}

impl Default for FConvexDecompositionSettings {
    /// Build default convex decomposition settings matching UE 6 conventions.
    fn default() -> Self {
        Self {
            max_hulls: 16,
            max_splits: 64,
            error_tolerance: 0.05,
            min_part_thickness: 1e-3,
            candidate_planes_per_axis: 5,
            negative_space: FSphereCovering::default(),
        }
    }
}

/// Single convex piece produced by `FConvexDecomposition3`.
#[derive(Debug, Default, Clone)]
pub struct FConvexDecompositionPart {
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<FIndex3i>,
    pub hull_volume: f64,
    pub solid_volume: f64,
    pub bounds_min: [f64; 3],
    pub bounds_max: [f64; 3],
}

impl FConvexDecompositionPart {
    /// Build a convex hull part from `points`, computing exact bounds and signed hull volume.
    pub fn from_points(points: Vec<[f64; 3]>, solid_volume_hint: Option<f64>) -> Option<Self> {
        if points.len() < 4 {
            return None;
        }
        let mut hull = FConvexHull3d::default();
        if !hull.solve(&points) || hull.triangles.is_empty() {
            return None;
        }
        let (bounds_min, bounds_max) = compute_point_bounds(&points);
        let hull_volume = compute_hull_volume(&points, &hull.triangles);
        let solid_volume = solid_volume_hint
            .unwrap_or(hull_volume * 0.85)
            .min(hull_volume);
        Some(Self {
            vertices: points,
            triangles: hull.triangles,
            hull_volume,
            solid_volume,
            bounds_min,
            bounds_max,
        })
    }

    /// Return the excess volume error (`hull_volume - solid_volume`) used to prioritize splits.
    pub fn volume_error(&self) -> f64 {
        (self.hull_volume - self.solid_volume).max(0.0)
    }

    /// Return the minimum bounding-box extent across all 3 axes.
    pub fn min_extent(&self) -> f64 {
        let ex = self.bounds_max[0] - self.bounds_min[0];
        let ey = self.bounds_max[1] - self.bounds_min[1];
        let ez = self.bounds_max[2] - self.bounds_min[2];
        ex.min(ey).min(ez)
    }
}

/// Compute exact axis-aligned bounds of a non-empty point cloud.
fn compute_point_bounds(points: &[[f64; 3]]) -> ([f64; 3], [f64; 3]) {
    let mut bmin = [f64::INFINITY; 3];
    let mut bmax = [f64::NEG_INFINITY; 3];
    for p in points {
        for axis in 0..3 {
            bmin[axis] = bmin[axis].min(p[axis]);
            bmax[axis] = bmax[axis].max(p[axis]);
        }
    }
    (bmin, bmax)
}

/// Compute exact closed polyhedron volume via divergence theorem `|sum(v0 . (v1 x v2)) / 6|`.
pub fn compute_hull_volume(vertices: &[[f64; 3]], triangles: &[FIndex3i]) -> f64 {
    let mut sum6 = 0.0;
    for tri in triangles {
        let a = vertices[tri.a as usize];
        let b = vertices[tri.b as usize];
        let c = vertices[tri.c as usize];
        sum6 += FMathd::dot3(a, FMathd::cross3(b, c));
    }
    (sum6 / 6.0).abs()
}

/// Compute closed `FDynamicMesh3` signed volume magnitude.
pub fn compute_mesh_volume(mesh: &FDynamicMesh3) -> f64 {
    let mut sum6 = 0.0;
    for tid in 0..mesh.max_triangle_id() {
        if !mesh.is_triangle(tid) {
            continue;
        }
        let tri = mesh.get_triangle(tid);
        let a = mesh.get_vertex(tri.a);
        let b = mesh.get_vertex(tri.b);
        let c = mesh.get_vertex(tri.c);
        sum6 += FMathd::dot3(a, FMathd::cross3(b, c));
    }
    (sum6 / 6.0).abs()
}

/// Test whether a convex hull overlaps a sphere matching UE 6 `ConvexPartVsSphereOverlap`.
pub fn convex_part_vs_sphere_overlap(
    part: &FConvexDecompositionPart,
    center: [f64; 3],
    radius: f64,
) -> bool {
    // Quick AABB rejection.
    for axis in 0..3 {
        if center[axis] + radius < part.bounds_min[axis]
            || center[axis] - radius > part.bounds_max[axis]
        {
            return false;
        }
    }
    if part.triangles.is_empty() {
        return false;
    }
    // Compute interior centroid so every face normal is guaranteed outward-pointing.
    let inv_n = 1.0 / (part.vertices.len().max(1) as f64);
    let mut centroid = [0.0; 3];
    for v in &part.vertices {
        centroid[0] += v[0] * inv_n;
        centroid[1] += v[1] * inv_n;
        centroid[2] += v[2] * inv_n;
    }
    for tri in &part.triangles {
        let a = part.vertices[tri.a as usize];
        let b = part.vertices[tri.b as usize];
        let c = part.vertices[tri.c as usize];
        let raw_n = FMathd::cross3(FMathd::sub3(b, a), FMathd::sub3(c, a));
        let len = FMathd::dot3(raw_n, raw_n).sqrt();
        if len <= SMALL_NUMBER {
            continue;
        }
        let mut n = FMathd::scale3(raw_n, 1.0 / len);
        if FMathd::dot3(n, FMathd::sub3(a, centroid)) < 0.0 {
            n = FMathd::scale3(n, -1.0);
        }
        let signed_dist = FMathd::dot3(FMathd::sub3(center, a), n);
        if signed_dist > radius {
            return false;
        }
    }
    true
}

/// Partition a point cloud across an axis-aligned plane `p[axis] = offset` with boundary overlap.
fn split_points_by_axis_plane(
    points: &[[f64; 3]],
    axis: usize,
    offset: f64,
    tol: f64,
) -> (Vec<[f64; 3]>, Vec<[f64; 3]>) {
    let mut left = Vec::new();
    let mut right = Vec::new();
    for &p in points {
        if p[axis] <= offset + tol {
            left.push(p);
        }
        if p[axis] >= offset - tol {
            right.push(p);
        }
    }
    (left, right)
}

/// Count how many negative-space spheres overlap `part`.
fn count_sphere_overlaps(part: &FConvexDecompositionPart, neg: &FSphereCovering) -> usize {
    neg.spheres
        .iter()
        .filter(|s| convex_part_vs_sphere_overlap(part, s.center, s.radius))
        .count()
}

/// Approximate 3D convex decomposition solver matching UE 6 `UE::Geometry::FConvexDecomposition3`.
#[derive(Debug, Default, Clone)]
pub struct FConvexDecomposition3 {
    pub decompositions: Vec<FConvexDecompositionPart>,
    pub negative_space: FSphereCovering,
}

impl FConvexDecomposition3 {
    /// Decompose `points` into up to `max_parts` convex hulls using concavity-guided plane splitting.
    pub fn compute(&mut self, points: &[[f64; 3]], max_parts: usize) -> usize {
        let settings = FConvexDecompositionSettings {
            max_hulls: max_parts,
            ..FConvexDecompositionSettings::default()
        };
        self.compute_with_settings(points, None, &settings)
    }

    /// Decompose a closed `FDynamicMesh3` into convex hulls with exact volume error and merging.
    pub fn compute_from_mesh(
        &mut self,
        mesh: &FDynamicMesh3,
        settings: &FConvexDecompositionSettings,
    ) -> usize {
        let mut points = Vec::new();
        for vid in 0..mesh.max_vertex_id() {
            if mesh.is_vertex(vid) {
                points.push(mesh.get_vertex(vid));
            }
        }
        let mesh_vol = compute_mesh_volume(mesh);
        self.compute_with_settings(
            &points,
            (mesh_vol > SMALL_NUMBER).then_some(mesh_vol),
            settings,
        )
    }

    /// Run iterative concavity-guided binary plane splitting followed by greedy proximity merging.
    pub fn compute_with_settings(
        &mut self,
        points: &[[f64; 3]],
        solid_volume_hint: Option<f64>,
        settings: &FConvexDecompositionSettings,
    ) -> usize {
        self.decompositions.clear();
        self.negative_space = settings.negative_space.clone();
        if points.len() < 4 || settings.max_hulls == 0 {
            return 0;
        }
        let Some(root) = FConvexDecompositionPart::from_points(points.to_vec(), solid_volume_hint)
        else {
            return 0;
        };
        self.decompositions.push(root);

        let split_budget = settings.max_splits.max(settings.max_hulls);
        let mut splits_done = 0usize;
        while splits_done < split_budget && self.decompositions.len() < settings.max_hulls * 2 {
            if !self.split_worst(settings) {
                break;
            }
            splits_done += 1;
        }

        if self.decompositions.len() > settings.max_hulls {
            self.merge_best(settings.max_hulls, f64::INFINITY);
        } else if settings.error_tolerance > 0.0 {
            let total_vol: f64 = self.decompositions.iter().map(|p| p.hull_volume).sum();
            self.merge_best(1, total_vol * settings.error_tolerance);
        }
        self.decompositions.len()
    }

    /// Split the highest-concavity (or negative-space-overlapping) part along its optimal cut plane.
    pub fn split_worst(&mut self, settings: &FConvexDecompositionSettings) -> bool {
        let mut worst_idx = None;
        let mut worst_score = 0.0f64;
        for (idx, part) in self.decompositions.iter().enumerate() {
            if part.vertices.len() < 8 || part.min_extent() <= settings.min_part_thickness {
                continue;
            }
            let neg_hits = count_sphere_overlaps(part, &self.negative_space);
            let score = part.volume_error() + (neg_hits as f64) * part.hull_volume.max(1.0);
            if score > worst_score {
                worst_score = score;
                worst_idx = Some(idx);
            }
        }
        let Some(idx) = worst_idx else {
            return false;
        };
        let parent = &self.decompositions[idx];
        let parent_vol = parent.hull_volume;
        let parent_neg = count_sphere_overlaps(parent, &self.negative_space);
        let k_planes = settings.candidate_planes_per_axis.max(1);

        let mut best_split: Option<(FConvexDecompositionPart, FConvexDecompositionPart, f64)> =
            None;
        let mut best_cost =
            parent_vol * (1.0 - 1e-3) + (parent_neg as f64) * parent_vol.max(1.0) * 10.0;

        for axis in 0..3 {
            let lo = parent.bounds_min[axis];
            let hi = parent.bounds_max[axis];
            let span = hi - lo;
            if span <= settings.min_part_thickness * 2.0 {
                continue;
            }
            for step in 1..=k_planes {
                let frac = (step as f64) / ((k_planes + 1) as f64);
                let offset = lo + span * frac;
                let (pts_l, pts_r) =
                    split_points_by_axis_plane(&parent.vertices, axis, offset, 1e-6 * span);
                if pts_l.len() < 4
                    || pts_r.len() < 4
                    || pts_l.len() == parent.vertices.len()
                    || pts_r.len() == parent.vertices.len()
                {
                    continue;
                }
                let ratio_l = (pts_l.len() as f64) / ((pts_l.len() + pts_r.len()) as f64);
                let Some(part_l) = FConvexDecompositionPart::from_points(
                    pts_l,
                    Some(parent.solid_volume * ratio_l),
                ) else {
                    continue;
                };
                let Some(part_r) = FConvexDecompositionPart::from_points(
                    pts_r,
                    Some(parent.solid_volume * (1.0 - ratio_l)),
                ) else {
                    continue;
                };
                if part_l.min_extent() < settings.min_part_thickness
                    || part_r.min_extent() < settings.min_part_thickness
                {
                    continue;
                }
                let child_vol = part_l.hull_volume + part_r.hull_volume;
                let child_neg = count_sphere_overlaps(&part_l, &self.negative_space)
                    + count_sphere_overlaps(&part_r, &self.negative_space);
                let cost = child_vol + (child_neg as f64) * parent_vol.max(1.0) * 10.0;
                if cost < best_cost {
                    best_cost = cost;
                    best_split = Some((part_l, part_r, cost));
                }
            }
        }

        let Some((part_l, part_r, _)) = best_split else {
            return false;
        };
        self.decompositions[idx] = part_l;
        self.decompositions.push(part_r);
        true
    }

    /// Greedily merge lowest-cost hull pairs until `len <= target_hulls` or merge cost exceeds `max_cost`.
    pub fn merge_best(&mut self, target_hulls: usize, max_cost: f64) -> usize {
        let mut merges = 0usize;
        while self.decompositions.len() > target_hulls.max(1) {
            let n = self.decompositions.len();
            let mut best_pair: Option<(usize, usize, FConvexDecompositionPart, f64)> = None;

            for i in 0..n {
                for j in (i + 1)..n {
                    let mut combined = Vec::with_capacity(
                        self.decompositions[i].vertices.len()
                            + self.decompositions[j].vertices.len(),
                    );
                    combined.extend_from_slice(&self.decompositions[i].vertices);
                    combined.extend_from_slice(&self.decompositions[j].vertices);
                    let solid =
                        self.decompositions[i].solid_volume + self.decompositions[j].solid_volume;
                    let Some(merged) = FConvexDecompositionPart::from_points(combined, Some(solid))
                    else {
                        continue;
                    };
                    if count_sphere_overlaps(&merged, &self.negative_space) > 0
                        && count_sphere_overlaps(&self.decompositions[i], &self.negative_space) == 0
                        && count_sphere_overlaps(&self.decompositions[j], &self.negative_space) == 0
                    {
                        continue;
                    }
                    let cost = (merged.hull_volume
                        - self.decompositions[i].hull_volume
                        - self.decompositions[j].hull_volume)
                        .max(0.0);
                    if cost <= max_cost
                        && best_pair
                            .as_ref()
                            .is_none_or(|(_, _, _, best_c)| cost < *best_c)
                    {
                        best_pair = Some((i, j, merged, cost));
                    }
                }
            }
            let Some((i, j, merged, _)) = best_pair else {
                break;
            };
            self.decompositions[i] = merged;
            self.decompositions.swap_remove(j);
            merges += 1;
        }
        merges
    }

    /// Return total convex hull volume across all current decomposition parts.
    pub fn total_hull_volume(&self) -> f64 {
        self.decompositions.iter().map(|p| p.hull_volume).sum()
    }
}
