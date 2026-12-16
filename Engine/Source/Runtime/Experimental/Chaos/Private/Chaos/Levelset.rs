//! 3D signed-distance-field grid, Fast Marching Method, and query engine matching UE 6 `FLevelSet`.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashSet};
use ue_core::transform::FVector;

use crate::FAABB3;
pub use crate::pbd_rigids_evolution::uniform_grid::FUniformGrid3;
use crate::pbd_rigids_evolution::uniform_grid::{
    add3 as add, closest_point_on_triangle, cross3 as cross, dot3 as dot, len3 as length,
};
use crate::pbd_rigids_evolution::uniform_grid::{
    scale3 as scale, segment_intersects_triangle, sub3 as sub,
};

const SMALL_NUMBER: f64 = 1e-8;
const KINDA_SMALL_NUMBER: f64 = 1e-4;

/// Mass properties estimated from interior level-set cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FLevelSetMassProperties {
    pub volume: f64,
    pub center_of_mass: FVector,
    pub inertia: [[f64; 3]; 3],
}

/// Raycast hit against a level-set zero isosurface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FLevelSetRaycastHit {
    pub distance: f64,
    pub position: FVector,
    pub normal: FVector,
}

/// Minimum translation distance report from a level-set overlap query.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FLevelSetMtd {
    pub normal: FVector,
    pub penetration: f64,
    pub position: FVector,
}

/// Min-heap entry for 3D Fast Marching Method ordering by `|phi|`.
#[derive(Clone, Copy, Debug)]
struct FmmNode {
    abs_phi: f64,
    cell: [usize; 3],
}

impl PartialEq for FmmNode {
    /// Compare heap entries by distance magnitude.
    fn eq(&self, other: &Self) -> bool {
        self.abs_phi.to_bits() == other.abs_phi.to_bits() && self.cell == other.cell
    }
}

impl Eq for FmmNode {}

impl Ord for FmmNode {
    /// Reverse ordering so `BinaryHeap` pops the smallest `|phi|` first.
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .abs_phi
            .total_cmp(&self.abs_phi)
            .then_with(|| other.cell.cmp(&self.cell))
    }
}

impl PartialOrd for FmmNode {
    /// Delegate partial ordering to total min-heap ordering.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Solve the 2D quadratic Eikonal update matching UE 6 `SolveQuadraticEquation`.
fn solve_quadratic_eikonal(phi: f64, phi_x: f64, phi_y: f64, dx: f64, dy: f64) -> f64 {
    let sign = if phi > 0.0 { 1.0 } else { -1.0 };
    if phi_x.abs() >= phi_y.abs() + dy {
        return phi_y + sign * dy;
    }
    if phi_y.abs() >= phi_x.abs() + dx {
        return phi_x + sign * dx;
    }
    let dx2 = dx * dx;
    let dy2 = dy * dy;
    let diff = phi_x - phi_y;
    let under_root = (dx2 + dy2 - diff * diff).max(0.0);
    (dy2 * phi_x + dx2 * phi_y + sign * dx * dy * under_root.sqrt()) / (dx2 + dy2)
}

/// 3D signed-distance-field grid matching UE 6 `Chaos::FLevelSet`.
#[derive(Clone, Debug)]
pub struct FLevelSet {
    pub grid: FUniformGrid3,
    pub phi: Vec<f64>,
    pub normals: Vec<FVector>,
    pub local_bounding_box: FAABB3,
    pub original_local_bounding_box: FAABB3,
    pub band_width: i32,
    pub is_convex: bool,
}

impl FLevelSet {
    /// Build a level set from an analytical implicit signed-distance callback using UE 6 FMM.
    pub fn from_implicit<F>(grid: FUniformGrid3, band_width: i32, sdf: F) -> Result<Self, String>
    where
        F: Fn(FVector) -> f64,
    {
        let n = grid.num_cells();
        let mut obj_phi = vec![0.0; n];
        for i in 0..grid.counts[0] {
            for j in 0..grid.counts[1] {
                for k in 0..grid.counts[2] {
                    let idx = grid.flat_index(i, j, k);
                    obj_phi[idx] = sdf(grid.location(i, j, k));
                }
            }
        }

        let mut phi = vec![f64::MAX; n];
        let mut interface_indices = Vec::new();
        let [nx, ny, nz] = grid.counts;
        for i in 0..nx {
            for j in 0..ny {
                for k in 0..nz {
                    let cur = obj_phi[grid.flat_index(i, j, k)];
                    let s = cur.signum();
                    let boundary = (i > 0 && obj_phi[grid.flat_index(i - 1, j, k)].signum() != s)
                        || (i + 1 < nx && obj_phi[grid.flat_index(i + 1, j, k)].signum() != s)
                        || (j > 0 && obj_phi[grid.flat_index(i, j - 1, k)].signum() != s)
                        || (j + 1 < ny && obj_phi[grid.flat_index(i, j + 1, k)].signum() != s)
                        || (k > 0 && obj_phi[grid.flat_index(i, j, k - 1)].signum() != s)
                        || (k + 1 < nz && obj_phi[grid.flat_index(i, j, k + 1)].signum() != s);
                    let idx = grid.flat_index(i, j, k);
                    if boundary {
                        phi[idx] = cur;
                        interface_indices.push([i, j, k]);
                    } else if cur < 0.0 {
                        phi[idx] = -f64::MAX;
                    }
                }
            }
        }

        let bbox = FAABB3::new(grid.min_corner, grid.max_corner);
        let mut level_set = Self {
            grid,
            phi,
            normals: vec![[1.0, 0.0, 0.0]; n],
            local_bounding_box: bbox,
            original_local_bounding_box: bbox,
            band_width,
            is_convex: true,
        };
        let stopping_distance =
            (band_width.max(0) as f64) * grid.dx[0].max(grid.dx[1]).max(grid.dx[2]);
        level_set.fill_with_fast_marching_method(stopping_distance, &interface_indices);
        level_set.clamp_to_band(stopping_distance);
        level_set.compute_normals();
        level_set.compute_convexity(&interface_indices);
        Ok(level_set)
    }

    /// Build a level set from a closed triangle mesh using UE 6 flood-fill sign correction + FMM.
    pub fn from_triangle_mesh(
        grid: FUniformGrid3,
        vertices: &[FVector],
        triangles: &[[usize; 3]],
        band_width: i32,
    ) -> Result<Self, String> {
        if triangles.is_empty() {
            return Err("Cannot build FLevelSet from empty triangle mesh".into());
        }
        let n = grid.num_cells();
        let mut blocked_x = vec![false; n];
        let mut blocked_y = vec![false; n];
        let mut blocked_z = vec![false; n];
        let mut phi = vec![f64::MAX; n];
        let mut interface_set: HashSet<[usize; 3]> = HashSet::new();
        let mut mesh_min = [f64::INFINITY; 3];
        let mut mesh_max = [f64::NEG_INFINITY; 3];

        let axis_blocked = |a: [usize; 3], b: [usize; 3], v0, v1, v2, tri_n| {
            segment_intersects_triangle(
                grid.location(a[0], a[1], a[2]),
                grid.location(b[0], b[1], b[2]),
                v0,
                v1,
                v2,
                tri_n,
            )
        };
        for tri in triangles {
            let v0 = *vertices
                .get(tri[0])
                .ok_or("Triangle vertex 0 out of range")?;
            let v1 = *vertices
                .get(tri[1])
                .ok_or("Triangle vertex 1 out of range")?;
            let v2 = *vertices
                .get(tri[2])
                .ok_or("Triangle vertex 2 out of range")?;
            let raw_n = cross(sub(v1, v0), sub(v2, v0));
            let n_len = length(raw_n);
            if n_len <= SMALL_NUMBER {
                continue;
            }
            let tri_n = scale(raw_n, 1.0 / n_len);
            let mut tmin = v0;
            let mut tmax = v0;
            for v in [v1, v2] {
                for axis in 0..3 {
                    tmin[axis] = tmin[axis].min(v[axis]);
                    tmax[axis] = tmax[axis].max(v[axis]);
                }
            }
            for axis in 0..3 {
                mesh_min[axis] = mesh_min[axis].min(tmin[axis]);
                mesh_max[axis] = mesh_max[axis].max(tmax[axis]);
            }
            let pad = scale(grid.dx, 0.5 + KINDA_SMALL_NUMBER);
            let start = grid.cell(sub(tmin, pad));
            let end = grid.cell(add(tmax, pad));
            for i in start[0]..=end[0] {
                for j in start[1]..=end[1] {
                    for k in start[2]..=end[2] {
                        let center = grid.location(i, j, k);
                        let dist =
                            length(sub(closest_point_on_triangle(v0, v1, v2, center), center));
                        let idx = grid.flat_index(i, j, k);
                        if dist < phi[idx] {
                            phi[idx] = dist;
                            interface_set.insert([i, j, k]);
                        }
                    }
                }
            }
            for i in (start[0] + 1)..=end[0] {
                for j in (start[1] + 1)..=end[1] {
                    for k in (start[2] + 1)..=end[2] {
                        let idx = grid.flat_index(i, j, k);
                        if !blocked_x[idx]
                            && axis_blocked([i, j, k], [i - 1, j, k], v0, v1, v2, tri_n)
                        {
                            blocked_x[idx] = true;
                        }
                        if !blocked_y[idx]
                            && axis_blocked([i, j, k], [i, j - 1, k], v0, v1, v2, tri_n)
                        {
                            blocked_y[idx] = true;
                        }
                        if !blocked_z[idx]
                            && axis_blocked([i, j, k], [i, j, k - 1], v0, v1, v2, tri_n)
                        {
                            blocked_z[idx] = true;
                        }
                    }
                }
            }
        }

        let mut interface_indices: Vec<[usize; 3]> = interface_set.into_iter().collect();
        interface_indices.sort_unstable();
        let bbox = FAABB3::new(grid.min_corner, grid.max_corner);
        let orig_bbox = if mesh_min[0].is_finite() {
            FAABB3::new(mesh_min, mesh_max)
        } else {
            bbox
        };

        let mut level_set = Self {
            grid,
            phi,
            normals: vec![[1.0, 0.0, 0.0]; n],
            local_bounding_box: bbox,
            original_local_bounding_box: orig_bbox,
            band_width,
            is_convex: true,
        };

        let stopping_distance =
            (band_width.max(0) as f64) * grid.dx[0].max(grid.dx[1]).max(grid.dx[2]);
        if stopping_distance > 0.0 {
            for v in &mut level_set.phi {
                *v = v.min(stopping_distance);
            }
        }
        level_set.correct_sign(&blocked_x, &blocked_y, &blocked_z, &mut interface_indices);
        level_set.fill_with_fast_marching_method(stopping_distance, &interface_indices);
        level_set.clamp_to_band(stopping_distance);
        level_set.compute_normals();
        level_set.compute_convexity(&interface_indices);
        Ok(level_set)
    }

    /// Offset every cell's signed distance by `value` (positive shrinks interior).
    pub fn shrink(&mut self, value: f64) {
        for v in &mut self.phi {
            *v += value;
        }
    }

    /// Evaluate the trilinearly interpolated signed distance at local point `x`.
    pub fn signed_distance(&self, x: FVector) -> f64 {
        let clamped = self.grid.clamp_minus_half(x);
        let diff = sub(clamped, x);
        let dist_sq = dot(diff, diff);
        let interp = self.grid.linearly_interpolate_scalar(&self.phi, clamped);
        if dist_sq > 0.0 {
            dist_sq.sqrt() + interp
        } else {
            interp
        }
    }

    /// Evaluate signed distance and outward unit normal at local point `x`.
    pub fn phi_with_normal(&self, x: FVector) -> (f64, FVector) {
        let clamped = self.grid.clamp_minus_half(x);
        let diff = sub(x, clamped);
        let dist_sq = dot(diff, diff);
        let normal = if dist_sq > SMALL_NUMBER {
            scale(diff, 1.0 / dist_sq.sqrt())
        } else {
            let n = self.grid.linearly_interpolate_vec3(&self.normals, clamped);
            let mag = length(n);
            if mag > SMALL_NUMBER {
                scale(n, 1.0 / mag)
            } else {
                [1.0, 0.0, 0.0]
            }
        };
        let interp = self.grid.linearly_interpolate_scalar(&self.phi, clamped);
        let phi = if dist_sq > 0.0 {
            dist_sq.sqrt() + interp
        } else {
            interp
        };
        (phi, normal)
    }

    /// Estimate negative-phi interior volume matching UE 6 `ApproximateNegativeMaterial`.
    pub fn approximate_negative_material(&self) -> f64 {
        let dx = self.grid.dx;
        let avg_radius = (dx[0] + dx[1] + dx[2]) / 3.0;
        let cell_vol = dx[0] * dx[1] * dx[2];
        let mut volume = 0.0;
        for &p in &self.phi {
            if p <= 0.0 {
                let cell_radius = avg_radius - p.abs();
                if cell_radius > KINDA_SMALL_NUMBER {
                    volume += cell_vol * (cell_radius / avg_radius).min(1.0);
                } else {
                    volume += cell_vol;
                }
            }
        }
        volume
    }

    /// Compute volume, center of mass, and inertia tensor from interior cells (`phi < 0`).
    pub fn compute_mass_properties(&self) -> FLevelSetMassProperties {
        let dx = self.grid.dx;
        let dx2 = [dx[0] * dx[0], dx[1] * dx[1], dx[2] * dx[2]];
        let cell_vol = dx[0] * dx[1] * dx[2];
        let mut cells = Vec::new();
        let mut com = [0.0; 3];
        for i in 0..self.grid.counts[0] {
            for j in 0..self.grid.counts[1] {
                for k in 0..self.grid.counts[2] {
                    if self.phi[self.grid.flat_index(i, j, k)] < 0.0 {
                        let loc = self.grid.location(i, j, k);
                        com = add(com, scale(loc, cell_vol));
                        cells.push(loc);
                    }
                }
            }
        }
        let n = cells.len() as f64;
        let volume = n * cell_vol;
        let mut inertia = [
            [cell_vol * n * (dx2[1] + dx2[2]) / 12.0, 0.0, 0.0],
            [0.0, cell_vol * n * (dx2[0] + dx2[2]) / 12.0, 0.0],
            [0.0, 0.0, cell_vol * n * (dx2[0] + dx2[1]) / 12.0],
        ];
        if volume > 0.0 {
            com = scale(com, 1.0 / volume);
        }
        for loc in cells {
            let d = sub(loc, com);
            let d2 = [d[0] * d[0], d[1] * d[1], d[2] * d[2]];
            inertia[0][0] += cell_vol * (d2[1] + d2[2]);
            inertia[1][1] += cell_vol * (d2[0] + d2[2]);
            inertia[2][2] += cell_vol * (d2[0] + d2[1]);
            let xy = -cell_vol * d[0] * d[1];
            let xz = -cell_vol * d[0] * d[2];
            let yz = -cell_vol * d[1] * d[2];
            inertia[0][1] += xy;
            inertia[1][0] += xy;
            inertia[0][2] += xz;
            inertia[2][0] += xz;
            inertia[1][2] += yz;
            inertia[2][1] += yz;
        }
        FLevelSetMassProperties {
            volume,
            center_of_mass: com,
            inertia,
        }
    }

    /// Return all grid cells whose signed distance is strictly less than `interior_threshold`.
    pub fn get_interior_cells(&self, interior_threshold: f64) -> Vec<[usize; 3]> {
        let mut out = Vec::new();
        for i in 0..self.grid.counts[0] {
            for j in 0..self.grid.counts[1] {
                for k in 0..self.grid.counts[2] {
                    if self.phi[self.grid.flat_index(i, j, k)] < interior_threshold {
                        out.push([i, j, k]);
                    }
                }
            }
        }
        out
    }

    /// Extract debug triangles across grid faces where `phi` changes sign.
    pub fn get_zero_isosurface_grid_cell_faces(&self) -> (Vec<FVector>, Vec<[usize; 3]>) {
        let [nx, ny, nz] = self.grid.counts;
        let dx = self.grid.dx;
        let mut verts = Vec::new();
        let mut tris = Vec::new();
        let mut push_quad = |quad: [FVector; 4], flip: bool| {
            let base = verts.len();
            verts.extend_from_slice(&quad);
            if flip {
                tris.push([base, base + 2, base + 1]);
                tris.push([base + 2, base, base + 3]);
            } else {
                tris.push([base, base + 1, base + 2]);
                tris.push([base + 2, base + 3, base]);
            }
        };
        for i in 0..(nx - 1) {
            for j in 0..(ny - 1) {
                for k in 0..(nz - 1) {
                    let s = self.phi[self.grid.flat_index(i, j, k)].signum();
                    let cell_min = self.grid.node(i, j, k);
                    let faces: [(f64, [FVector; 4], bool); 3] = [
                        (
                            self.phi[self.grid.flat_index(i + 1, j, k)].signum(),
                            [
                                add(cell_min, [dx[0], 0.0, 0.0]),
                                add(cell_min, [dx[0], dx[1], 0.0]),
                                add(cell_min, [dx[0], dx[1], dx[2]]),
                                add(cell_min, [dx[0], 0.0, dx[2]]),
                            ],
                            false,
                        ),
                        (
                            self.phi[self.grid.flat_index(i, j + 1, k)].signum(),
                            [
                                add(cell_min, [0.0, dx[1], 0.0]),
                                add(cell_min, [dx[0], dx[1], 0.0]),
                                add(cell_min, [dx[0], dx[1], dx[2]]),
                                add(cell_min, [0.0, dx[1], dx[2]]),
                            ],
                            true,
                        ),
                        (
                            self.phi[self.grid.flat_index(i, j, k + 1)].signum(),
                            [
                                add(cell_min, [0.0, 0.0, dx[2]]),
                                add(cell_min, [dx[0], 0.0, dx[2]]),
                                add(cell_min, [dx[0], dx[1], dx[2]]),
                                add(cell_min, [0.0, dx[1], dx[2]]),
                            ],
                            false,
                        ),
                    ];
                    for (sn, quad, invert) in faces {
                        if s != sn {
                            push_quad(quad, if invert { s > sn } else { s < sn });
                        }
                    }
                }
            }
        }
        (verts, tris)
    }

    /// Raymarch the zero isosurface along unit direction `dir` up to `max_distance`.
    pub fn raycast(
        &self,
        origin: FVector,
        dir: FVector,
        max_distance: f64,
    ) -> Option<FLevelSetRaycastHit> {
        if max_distance <= 0.0 {
            return None;
        }
        let dir_len = length(dir);
        if dir_len <= SMALL_NUMBER {
            return None;
        }
        let unit_dir = scale(dir, 1.0 / dir_len);
        let min_step = self.grid.dx[0].min(self.grid.dx[1]).min(self.grid.dx[2]) * 0.25;
        let mut t = 0.0;
        let mut prev_t = 0.0;
        let mut prev_phi = self.signed_distance(origin);
        if prev_phi <= 0.0 {
            let (_, normal) = self.phi_with_normal(origin);
            return Some(FLevelSetRaycastHit {
                distance: 0.0,
                position: origin,
                normal,
            });
        }

        for _ in 0..512 {
            let step = prev_phi.max(min_step);
            t = (t + step).min(max_distance);
            let p = add(origin, scale(unit_dir, t));
            let cur_phi = self.signed_distance(p);
            if cur_phi <= KINDA_SMALL_NUMBER {
                let mut lo = prev_t;
                let mut hi = t;
                for _ in 0..16 {
                    let mid = 0.5 * (lo + hi);
                    let mp = add(origin, scale(unit_dir, mid));
                    if self.signed_distance(mp) > 0.0 {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let hit_t = 0.5 * (lo + hi);
                let hit_pos = add(origin, scale(unit_dir, hit_t));
                let (_, normal) = self.phi_with_normal(hit_pos);
                return Some(FLevelSetRaycastHit {
                    distance: hit_t,
                    position: hit_pos,
                    normal,
                });
            }
            if t >= max_distance {
                break;
            }
            prev_t = t;
            prev_phi = cur_phi;
        }
        None
    }

    /// Test overlap between a sphere and this level set, returning MTD when overlapping.
    pub fn overlap_sphere(&self, center: FVector, radius: f64) -> Option<FLevelSetMtd> {
        let (phi, normal) = self.phi_with_normal(center);
        let penetration = radius - phi;
        if penetration >= 0.0 {
            Some(FLevelSetMtd {
                normal,
                penetration,
                position: add(center, scale(normal, -phi)),
            })
        } else {
            None
        }
    }

    /// Clamp signed distance magnitudes to the narrow-band stopping distance when enabled.
    fn clamp_to_band(&mut self, stopping_distance: f64) {
        if stopping_distance > 0.0 {
            for v in &mut self.phi {
                if v.abs() > stopping_distance {
                    *v = if *v > 0.0 {
                        stopping_distance
                    } else {
                        -stopping_distance
                    };
                }
            }
        }
    }

    /// Assign interior/exterior signs via 3D 6-neighbor flood fill against blocked triangle faces.
    fn correct_sign(
        &mut self,
        blocked_x: &[bool],
        blocked_y: &[bool],
        blocked_z: &[bool],
        interface_indices: &mut Vec<[usize; 3]>,
    ) {
        let [nx, ny, nz] = self.grid.counts;
        let mut color = vec![-1i32; self.grid.num_cells()];
        let mut next_color = -1i32;

        for i in 0..nx {
            for j in 0..ny {
                for k in 0..nz {
                    let idx = self.grid.flat_index(i, j, k);
                    if color[idx] == -1 {
                        next_color += 1;
                        self.flood_fill_from_cell(
                            [i, j, k],
                            next_color,
                            [blocked_x, blocked_y, blocked_z],
                            &mut color,
                        );
                    }
                }
            }
        }

        let mut is_inside = vec![true; (next_color + 1) as usize];
        for i in 0..nx {
            for j in 0..ny {
                for k in 0..nz {
                    if i == 0 || i + 1 == nx || j == 0 || j + 1 == ny || k == 0 || k + 1 == nz {
                        is_inside[color[self.grid.flat_index(i, j, k)] as usize] = false;
                    }
                }
            }
        }

        for idx in 0..self.phi.len() {
            if is_inside[color[idx] as usize] {
                self.phi[idx] = -self.phi[idx];
            }
        }

        interface_indices.retain(|&[i, j, k]| {
            let idx = self.grid.flat_index(i, j, k);
            if !is_inside[color[idx] as usize] {
                return true;
            }
            let fully_inside = i > 0
                && i + 1 < nx
                && j > 0
                && j + 1 < ny
                && k > 0
                && k + 1 < nz
                && is_inside[color[self.grid.flat_index(i - 1, j, k)] as usize]
                && is_inside[color[self.grid.flat_index(i + 1, j, k)] as usize]
                && is_inside[color[self.grid.flat_index(i, j - 1, k)] as usize]
                && is_inside[color[self.grid.flat_index(i, j + 1, k)] as usize]
                && is_inside[color[self.grid.flat_index(i, j, k - 1)] as usize]
                && is_inside[color[self.grid.flat_index(i, j, k + 1)] as usize];
            if fully_inside {
                self.phi[idx] = -f64::MAX;
                false
            } else {
                true
            }
        });
    }

    /// Flood-fill a connected grid region separated by blocked faces.
    fn flood_fill_from_cell(
        &self,
        root: [usize; 3],
        fill_color: i32,
        blocked: [&[bool]; 3],
        color: &mut [i32],
    ) {
        let counts = self.grid.counts;
        let mut stack = vec![root];
        while let Some(cell) = stack.pop() {
            let idx = self.grid.flat_index(cell[0], cell[1], cell[2]);
            if color[idx] == fill_color {
                continue;
            }
            color[idx] = fill_color;
            for axis in 0..3 {
                if cell[axis] + 1 < counts[axis] {
                    let mut p = cell;
                    p[axis] += 1;
                    let nidx = self.grid.flat_index(p[0], p[1], p[2]);
                    if !blocked[axis][nidx] && color[nidx] != fill_color {
                        stack.push(p);
                    }
                }
                if cell[axis] > 0 && !blocked[axis][idx] {
                    let mut m = cell;
                    m[axis] -= 1;
                    let nidx = self.grid.flat_index(m[0], m[1], m[2]);
                    if color[nidx] != fill_color {
                        stack.push(m);
                    }
                }
            }
        }
    }

    /// Propagate signed distances outward from interface cells via 3D Fast Marching Method.
    fn fill_with_fast_marching_method(
        &mut self,
        stopping_distance: f64,
        interface_indices: &[[usize; 3]],
    ) {
        let n = self.grid.num_cells();
        let mut done = vec![false; n];
        let mut heap = BinaryHeap::new();
        for &cell in interface_indices {
            let idx = self.grid.flat_index(cell[0], cell[1], cell[2]);
            if !done[idx] {
                done[idx] = true;
                heap.push(FmmNode {
                    abs_phi: self.phi[idx].abs(),
                    cell,
                });
            }
        }

        let [nx, ny, nz] = self.grid.counts;
        while let Some(node) = heap.pop() {
            let idx = self
                .grid
                .flat_index(node.cell[0], node.cell[1], node.cell[2]);
            if node.abs_phi > self.phi[idx].abs() + SMALL_NUMBER {
                continue;
            }
            if stopping_distance > 0.0 && self.phi[idx].abs() > stopping_distance {
                break;
            }
            done[idx] = true;
            let [i, j, k] = node.cell;
            let neighbors = [
                (i > 0).then(|| [i - 1, j, k]),
                (i + 1 < nx).then(|| [i + 1, j, k]),
                (j > 0).then(|| [i, j - 1, k]),
                (j + 1 < ny).then(|| [i, j + 1, k]),
                (k > 0).then(|| [i, j, k - 1]),
                (k + 1 < nz).then(|| [i, j, k + 1]),
            ];
            for nb in neighbors.into_iter().flatten() {
                let nidx = self.grid.flat_index(nb[0], nb[1], nb[2]);
                if !done[nidx] {
                    let updated = self.compute_phi(&done, nb);
                    if updated.abs() < self.phi[nidx].abs() {
                        self.phi[nidx] = updated;
                        heap.push(FmmNode {
                            abs_phi: updated.abs(),
                            cell: nb,
                        });
                    }
                }
            }
        }
    }

    /// Solve the 1D/2D/3D Eikonal equation for one FMM cell matching UE 6 `FLevelSet::ComputePhi`.
    fn compute_phi(&self, done: &[bool], cell: [usize; 3]) -> f64 {
        let mut num_axes = 0usize;
        let mut nb_phi = [0.0; 3];
        let mut nb_dx = [0.0; 3];
        for axis in 0..3 {
            let mut best: Option<f64> = None;
            for delta in [-1isize, 1isize] {
                let nc = cell[axis] as isize + delta;
                if nc >= 0 && (nc as usize) < self.grid.counts[axis] {
                    let mut nb = cell;
                    nb[axis] = nc as usize;
                    let nidx = self.grid.flat_index(nb[0], nb[1], nb[2]);
                    if done[nidx] {
                        let v = self.phi[nidx];
                        if best.is_none_or(|cur| v.abs() < cur.abs()) {
                            best = Some(v);
                        }
                    }
                }
            }
            if let Some(v) = best {
                nb_dx[num_axes] = self.grid.dx[axis];
                nb_phi[num_axes] = v;
                num_axes += 1;
            }
        }
        let cur_phi = self.phi[self.grid.flat_index(cell[0], cell[1], cell[2])];
        let sign = if cur_phi > 0.0 { 1.0 } else { -1.0 };
        match num_axes {
            0 => return cur_phi,
            1 => return sign * (nb_phi[0].abs() + nb_dx[0]),
            _ => {}
        }
        let q_xy = solve_quadratic_eikonal(cur_phi, nb_phi[0], nb_phi[1], nb_dx[0], nb_dx[1]);
        if num_axes == 2 || nb_phi[2].abs() > q_xy.abs() {
            return q_xy;
        }
        let q_xz = solve_quadratic_eikonal(cur_phi, nb_phi[0], nb_phi[2], nb_dx[0], nb_dx[2]);
        if nb_phi[1].abs() > q_xz.abs() {
            return q_xz;
        }
        let q_yz = solve_quadratic_eikonal(cur_phi, nb_phi[1], nb_phi[2], nb_dx[1], nb_dx[2]);
        if nb_phi[0].abs() > q_yz.abs() {
            return q_yz;
        }
        let (dx2, dy2, dz2) = (
            nb_dx[0] * nb_dx[0],
            nb_dx[1] * nb_dx[1],
            nb_dx[2] * nb_dx[2],
        );
        let (dx2dy2, dx2dz2, dy2dz2) = (dx2 * dy2, dx2 * dz2, dy2 * dz2);
        let (xmy, xmz, ymz) = (
            nb_phi[0] - nb_phi[1],
            nb_phi[0] - nb_phi[2],
            nb_phi[1] - nb_phi[2],
        );
        let under =
            (dx2dy2 + dx2dz2 + dy2dz2 - dx2 * ymz * ymz - dy2 * xmz * xmz - dz2 * xmy * xmy)
                .max(0.0);
        (dy2dz2 * nb_phi[0]
            + dx2dz2 * nb_phi[1]
            + dx2dy2 * nb_phi[2]
            + sign * nb_dx[0] * nb_dx[1] * nb_dx[2] * under.sqrt())
            / (dx2dy2 + dx2dz2 + dy2dz2)
    }

    /// Compute central-difference unit normals at every grid cell.
    fn compute_normals(&mut self) {
        let [nx, ny, nz] = self.grid.counts;
        let dx = self.grid.dx;
        for i in 0..nx {
            for j in 0..ny {
                for k in 0..nz {
                    let x = self.grid.location(i, j, k);
                    let gx = (self.signed_distance(add(x, [dx[0], 0.0, 0.0]))
                        - self.signed_distance(sub(x, [dx[0], 0.0, 0.0])))
                        / (2.0 * dx[0]);
                    let gy = (self.signed_distance(add(x, [0.0, dx[1], 0.0]))
                        - self.signed_distance(sub(x, [0.0, dx[1], 0.0])))
                        / (2.0 * dx[1]);
                    let gz = (self.signed_distance(add(x, [0.0, 0.0, dx[2]]))
                        - self.signed_distance(sub(x, [0.0, 0.0, dx[2]])))
                        / (2.0 * dx[2]);
                    let g = [gx, gy, gz];
                    let mag = length(g);
                    let idx = self.grid.flat_index(i, j, k);
                    self.normals[idx] = if mag > SMALL_NUMBER {
                        scale(g, 1.0 / mag)
                    } else {
                        [1.0, 0.0, 0.0]
                    };
                }
            }
        }
    }

    /// Estimate surface convexity via mean-curvature sign across negative interface cells.
    fn compute_convexity(&mut self, interface_indices: &[[usize; 3]]) {
        self.is_convex = true;
        let [nx, ny, nz] = self.grid.counts;
        let dx = self.grid.dx;
        let mut ref_sign = 0i32;

        let sample = |i: isize, j: isize, k: isize| -> f64 {
            let ci = i.clamp(0, (nx - 1) as isize) as usize;
            let cj = j.clamp(0, (ny - 1) as isize) as usize;
            let ck = k.clamp(0, (nz - 1) as isize) as usize;
            self.phi[self.grid.flat_index(ci, cj, ck)]
        };

        for &[i, j, k] in interface_indices {
            let p0 = self.phi[self.grid.flat_index(i, j, k)];
            if p0 > 0.0 {
                continue;
            }
            let (ii, jj, kk) = (i as isize, j as isize, k as isize);
            let px = (sample(ii + 1, jj, kk) - sample(ii - 1, jj, kk)) / (2.0 * dx[0]);
            let py = (sample(ii, jj + 1, kk) - sample(ii, jj - 1, kk)) / (2.0 * dx[1]);
            let pz = (sample(ii, jj, kk + 1) - sample(ii, jj, kk - 1)) / (2.0 * dx[2]);
            let pxx =
                (sample(ii - 1, jj, kk) + sample(ii + 1, jj, kk) - 2.0 * p0) / (dx[0] * dx[0]);
            let pyy =
                (sample(ii, jj - 1, kk) + sample(ii, jj + 1, kk) - 2.0 * p0) / (dx[1] * dx[1]);
            let pzz =
                (sample(ii, jj, kk - 1) + sample(ii, jj, kk + 1) - 2.0 * p0) / (dx[2] * dx[2]);
            let pxy = (sample(ii + 1, jj + 1, kk) + sample(ii - 1, jj - 1, kk)
                - sample(ii - 1, jj + 1, kk)
                - sample(ii + 1, jj - 1, kk))
                / (4.0 * dx[0] * dx[1]);
            let pxz = (sample(ii + 1, jj, kk + 1) + sample(ii - 1, jj, kk - 1)
                - sample(ii - 1, jj, kk + 1)
                - sample(ii + 1, jj, kk - 1))
                / (4.0 * dx[0] * dx[2]);
            let pyz = (sample(ii, jj + 1, kk + 1) + sample(ii, jj - 1, kk - 1)
                - sample(ii, jj - 1, kk + 1)
                - sample(ii, jj + 1, kk - 1))
                / (4.0 * dx[1] * dx[2]);

            let denom = (px * px + py * py + pz * pz).sqrt();
            if denom > SMALL_NUMBER {
                let curv = -(px * px * pyy - 2.0 * px * py * pxy + py * py * pxx + px * px * pzz
                    - 2.0 * px * pz * pxz
                    + pz * pz * pxx
                    + py * py * pzz
                    - 2.0 * py * pz * pyz
                    + pz * pz * pyy)
                    / (denom * denom * denom);
                let local_sign = if curv > KINDA_SMALL_NUMBER {
                    1
                } else if curv < -KINDA_SMALL_NUMBER {
                    -1
                } else {
                    0
                };
                if ref_sign == 0 {
                    ref_sign = local_sign;
                } else if local_sign != 0 && local_sign != ref_sign {
                    self.is_convex = false;
                    return;
                }
            }
        }
    }
}
