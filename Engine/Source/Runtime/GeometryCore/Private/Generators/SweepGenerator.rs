use crate::generators_disc_mesh_generator::FMeshShapeGenerator;
use crate::index_util::FIndex3i;
use crate::math_util::FMathd;
use crate::polygon_triangulation::triangulate_simple_polygon_2d;

/// End-cap style for swept profiles matching UE 6 FSweepGeneratorBase::ECapType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ESweepCapType {
    #[default]
    None,
    FlatTriangulated,
    FlatMidpointFan,
}

/// Sweeps a 2D cross-section polygon along a 3D spine path with parallel-transport frames matching UE 6 FSweepGeneratorBase.
#[derive(Debug, Default, Clone)]
pub struct FSweepGenerator {
    pub shape: FMeshShapeGenerator,
    pub cross_section: Vec<[f64; 2]>,
    pub path: Vec<[f64; 3]>,
    pub profile_curve_is_closed: bool,
    pub path_is_loop: bool,
    pub caps: [ESweepCapType; 2],
}

impl FSweepGenerator {
    /// Generate the swept tubular/extruded surface and optional start/end caps.
    pub fn generate(&mut self) -> &FMeshShapeGenerator {
        self.shape = FMeshShapeGenerator::default();
        let n_x = self.cross_section.len();
        let n_p = self.path.len();
        if n_x < 2 || n_p < 2 {
            return &self.shape;
        }
        let mut prev_t = FMathd::normalized3(FMathd::sub3(self.path[1], self.path[0]));
        let seed_up = if prev_t[2].abs() < 0.9 {
            [0.0, 0.0, 1.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let mut right = FMathd::normalized3(FMathd::cross3(seed_up, prev_t));
        let mut up = FMathd::normalized3(FMathd::cross3(prev_t, right));

        for pi in 0..n_p {
            let tangent = if pi == 0 {
                FMathd::normalized3(FMathd::sub3(self.path[1], self.path[0]))
            } else if pi + 1 == n_p {
                FMathd::normalized3(FMathd::sub3(self.path[pi], self.path[pi - 1]))
            } else {
                FMathd::normalized3(FMathd::sub3(self.path[pi + 1], self.path[pi - 1]))
            };
            let proj = FMathd::sub3(right, FMathd::scale3(tangent, FMathd::dot3(right, tangent)));
            if FMathd::dot3(proj, proj) > 1.0e-10 {
                right = FMathd::normalized3(proj);
                up = FMathd::normalized3(FMathd::cross3(tangent, right));
            }
            prev_t = tangent;
            let _ = prev_t;
            let v_coord = 1.0 - pi as f32 / (n_p - 1) as f32;
            for (xi, &[cx, cy]) in self.cross_section.iter().enumerate() {
                let pos = FMathd::add3(
                    self.path[pi],
                    FMathd::add3(FMathd::scale3(right, cx), FMathd::scale3(up, cy)),
                );
                let u_coord = 1.0 - xi as f32 / n_x.max(1) as f32;
                self.shape.vertices.push(pos);
                self.shape.uvs.push([u_coord, v_coord]);
                self.shape
                    .normals
                    .push([up[0] as f32, up[1] as f32, up[2] as f32]);
            }
        }

        let path_segs = if self.path_is_loop { n_p } else { n_p - 1 };
        let prof_segs = if self.profile_curve_is_closed {
            n_x
        } else {
            n_x - 1
        };
        for pi in 0..path_segs {
            let pj = (pi + 1) % n_p;
            for xi in 0..prof_segs {
                let xj = (xi + 1) % n_x;
                let v00 = (pi * n_x + xi) as i32;
                let v01 = (pi * n_x + xj) as i32;
                let v10 = (pj * n_x + xi) as i32;
                let v11 = (pj * n_x + xj) as i32;
                self.shape.triangles.push(FIndex3i::new(v00, v10, v11));
                self.shape.triangle_polygon_ids.push(0);
                self.shape.triangles.push(FIndex3i::new(v00, v11, v01));
                self.shape.triangle_polygon_ids.push(0);
            }
        }

        if !self.path_is_loop && self.profile_curve_is_closed && n_x >= 3 {
            let cap_tris = triangulate_simple_polygon_2d(&self.cross_section, false);
            if self.caps[0] != ESweepCapType::None {
                for t in &cap_tris {
                    self.shape.triangles.push(FIndex3i::new(t.a, t.c, t.b));
                    self.shape.triangle_polygon_ids.push(1);
                }
            }
            if self.caps[1] != ESweepCapType::None {
                let offset = ((n_p - 1) * n_x) as i32;
                for t in &cap_tris {
                    self.shape.triangles.push(FIndex3i::new(
                        offset + t.a,
                        offset + t.b,
                        offset + t.c,
                    ));
                    self.shape.triangle_polygon_ids.push(2);
                }
            }
        }
        &self.shape
    }
}
