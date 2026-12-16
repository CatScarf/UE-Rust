use crate::generators_disc_mesh_generator::FMeshShapeGenerator;
use crate::index_util::FIndex3i;
use crate::math_util::FMathd;

/// Surface lofting generator across a sequence of equal-count 3D profile curves matching UE 6 FLoftGenerator.
#[derive(Debug, Default, Clone)]
pub struct FLoftGenerator {
    pub shape: FMeshShapeGenerator,
    pub curves: Vec<Vec<[f64; 3]>>,
    pub loft_curves_are_closed: bool,
    pub loop_along_loft: bool,
    pub curve_tex_coord: Vec<f32>,
    pub loft_tex_coord: Vec<f32>,
}

impl FLoftGenerator {
    /// Return true when at least two non-empty curves of equal vertex count are provided.
    pub fn validate_curves(&self) -> bool {
        if self.curves.len() < 2 || self.curves[0].len() < 2 {
            return false;
        }
        let n = self.curves[0].len();
        self.curves.iter().all(|c| c.len() == n)
    }

    /// Compute normalized arc-length UVs along both profile curves and loft centroids matching UE 6 SetTexCoordsFromArcLengths.
    pub fn set_tex_coords_from_arc_lengths(&mut self) {
        self.curve_tex_coord.clear();
        self.loft_tex_coord.clear();
        if !self.validate_curves() {
            return;
        }
        let curve_len = self.curves[0].len();
        let num_u = if self.loft_curves_are_closed {
            curve_len + 1
        } else {
            curve_len
        };
        let mut avg_u = vec![0.0f32; num_u];
        for c in &self.curves {
            let arc = normalized_arc_lengths(c, num_u);
            for (dst, &src) in avg_u.iter_mut().zip(arc.iter()) {
                *dst += src / self.curves.len() as f32;
            }
        }
        for u in &mut avg_u {
            *u = 1.0 - *u;
        }
        self.curve_tex_coord = avg_u;

        let centroids: Vec<[f64; 3]> = self
            .curves
            .iter()
            .map(|c| {
                let mut sum = [0.0; 3];
                for &p in c {
                    sum[0] += p[0];
                    sum[1] += p[1];
                    sum[2] += p[2];
                }
                let inv = 1.0 / c.len() as f64;
                [sum[0] * inv, sum[1] * inv, sum[2] * inv]
            })
            .collect();
        let num_v = if self.loop_along_loft {
            self.curves.len() + 1
        } else {
            self.curves.len()
        };
        let mut v_coords = normalized_arc_lengths(&centroids, num_v);
        for v in &mut v_coords {
            *v = 1.0 - *v;
        }
        self.loft_tex_coord = v_coords;
    }

    /// Generate the lofted triangle strip mesh connecting consecutive curves.
    pub fn generate(&mut self) -> &FMeshShapeGenerator {
        self.shape = FMeshShapeGenerator::default();
        if !self.validate_curves() {
            return &self.shape;
        }
        if self.curve_tex_coord.is_empty() || self.loft_tex_coord.is_empty() {
            self.set_tex_coords_from_arc_lengths();
        }
        let num_curves = self.curves.len();
        let pts_per_curve = self.curves[0].len();
        for (ci, curve) in self.curves.iter().enumerate() {
            let v_uv = self.loft_tex_coord.get(ci).copied().unwrap_or(0.0);
            for (pi, &pt) in curve.iter().enumerate() {
                let u_uv = self.curve_tex_coord.get(pi).copied().unwrap_or(0.0);
                self.shape.vertices.push(pt);
                self.shape.uvs.push([u_uv, v_uv]);
                self.shape.normals.push([0.0, 0.0, 1.0]);
            }
        }
        let curve_segs = if self.loop_along_loft {
            num_curves
        } else {
            num_curves - 1
        };
        let profile_segs = if self.loft_curves_are_closed {
            pts_per_curve
        } else {
            pts_per_curve - 1
        };
        for ci in 0..curve_segs {
            let cj = (ci + 1) % num_curves;
            for pi in 0..profile_segs {
                let pj = (pi + 1) % pts_per_curve;
                let v00 = (ci * pts_per_curve + pi) as i32;
                let v01 = (ci * pts_per_curve + pj) as i32;
                let v10 = (cj * pts_per_curve + pi) as i32;
                let v11 = (cj * pts_per_curve + pj) as i32;
                self.shape.triangles.push(FIndex3i::new(v00, v10, v11));
                self.shape.triangle_polygon_ids.push(ci as i32);
                self.shape.triangles.push(FIndex3i::new(v00, v11, v01));
                self.shape.triangle_polygon_ids.push(ci as i32);
            }
        }
        &self.shape
    }
}

/// Compute `[0, 1]` cumulative normalized arc lengths along `points`.
fn normalized_arc_lengths(points: &[[f64; 3]], num_values: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(num_values);
    let mut running = 0.0;
    out.push(0.0f32);
    for idx in 1..num_values {
        let prev = points[(idx - 1) % points.len()];
        let cur = points[idx % points.len()];
        let d = FMathd::sub3(cur, prev);
        running += FMathd::dot3(d, d).sqrt();
        out.push(running as f32);
    }
    let even = 1.0 / (num_values.saturating_sub(1).max(1)) as f32;
    for (i, val) in out.iter_mut().enumerate() {
        *val = if running > FMathd::ZERO_TOLERANCE {
            *val / running as f32
        } else {
            i as f32 * even
        };
    }
    out
}
