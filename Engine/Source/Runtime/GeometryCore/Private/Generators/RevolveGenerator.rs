use crate::generators_disc_mesh_generator::FMeshShapeGenerator;
use crate::index_util::FIndex3i;
use crate::math_util::FMathd;

/// Surface-of-revolution mesh generator matching UE 6 FRevolveGenerator.
#[derive(Debug, Clone)]
pub struct FRevolveGenerator {
    pub shape: FMeshShapeGenerator,
    pub profile_curve: Vec<[f64; 3]>,
    pub revolution_axis_origin: [f64; 3],
    pub revolution_axis_direction: [f64; 3],
    pub degrees: f64,
    pub steps: usize,
    pub profile_is_closed: bool,
    pub weld_full_revolution: bool,
}

impl Default for FRevolveGenerator {
    /// Construct a 360-degree revolution generator around the Z axis with 16 steps.
    fn default() -> Self {
        Self {
            shape: FMeshShapeGenerator::default(),
            profile_curve: Vec::new(),
            revolution_axis_origin: [0.0; 3],
            revolution_axis_direction: [0.0, 0.0, 1.0],
            degrees: 360.0,
            steps: 16,
            profile_is_closed: false,
            weld_full_revolution: true,
        }
    }
}

impl FRevolveGenerator {
    /// Sweep `profile_curve` around `(revolution_axis_origin, revolution_axis_direction)` into a mesh.
    pub fn generate(&mut self) -> &FMeshShapeGenerator {
        self.shape = FMeshShapeGenerator::default();
        let n_prof = self.profile_curve.len();
        if n_prof < 2 || self.steps < 1 {
            return &self.shape;
        }
        let axis = FMathd::normalized3(self.revolution_axis_direction);
        let full = self.weld_full_revolution && (self.degrees.abs() - 360.0).abs() <= 1.0e-3;
        let num_rings = if full { self.steps } else { self.steps + 1 };
        let rad_total = self.degrees.to_radians();

        for s in 0..num_rings {
            let t = s as f64 / self.steps as f64;
            let angle = rad_total * t;
            for (pi, &pt) in self.profile_curve.iter().enumerate() {
                let rel = FMathd::sub3(pt, self.revolution_axis_origin);
                let rot = rodrigues_rotate(rel, axis, angle);
                self.shape
                    .vertices
                    .push(FMathd::add3(self.revolution_axis_origin, rot));
                self.shape
                    .uvs
                    .push([t as f32, pi as f32 / (n_prof - 1) as f32]);
                self.shape.normals.push([0.0, 0.0, 1.0]);
            }
        }
        let ring_segs = if full { num_rings } else { num_rings - 1 };
        let prof_segs = if self.profile_is_closed {
            n_prof
        } else {
            n_prof - 1
        };
        for s in 0..ring_segs {
            let s_next = (s + 1) % num_rings;
            for pi in 0..prof_segs {
                let pj = (pi + 1) % n_prof;
                let v00 = (s * n_prof + pi) as i32;
                let v01 = (s * n_prof + pj) as i32;
                let v10 = (s_next * n_prof + pi) as i32;
                let v11 = (s_next * n_prof + pj) as i32;
                self.shape.triangles.push(FIndex3i::new(v00, v10, v11));
                self.shape.triangle_polygon_ids.push(s as i32);
                self.shape.triangles.push(FIndex3i::new(v00, v11, v01));
                self.shape.triangle_polygon_ids.push(s as i32);
            }
        }
        &self.shape
    }
}

/// Rotate `v` around unit `axis` by `angle` radians (Rodrigues formula).
fn rodrigues_rotate(v: [f64; 3], axis: [f64; 3], angle: f64) -> [f64; 3] {
    let (s, c) = angle.sin_cos();
    let k_cross_v = FMathd::cross3(axis, v);
    let k_dot_v = FMathd::dot3(axis, v);
    FMathd::add3(
        FMathd::scale3(v, c),
        FMathd::add3(
            FMathd::scale3(k_cross_v, s),
            FMathd::scale3(axis, k_dot_v * (1.0 - c)),
        ),
    )
}
