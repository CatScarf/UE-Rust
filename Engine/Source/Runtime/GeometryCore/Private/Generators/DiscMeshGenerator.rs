use crate::dynamic_mesh3::FDynamicMesh3;
use crate::index_util::{FIndex2i, FIndex3i};

/// Common procedural shape mesh buffer matching UE 6 FMeshShapeGenerator.
#[derive(Debug, Default, Clone)]
pub struct FMeshShapeGenerator {
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<FIndex3i>,
    pub triangle_polygon_ids: Vec<i32>,
    pub uvs: Vec<[f32; 2]>,
    pub normals: Vec<[f32; 3]>,
}

impl FMeshShapeGenerator {
    /// Convert generated buffers into a live FDynamicMesh3.
    pub fn to_dynamic_mesh(&self) -> FDynamicMesh3 {
        let mut mesh = FDynamicMesh3::with_components(true, false, true, true);
        for (i, &pos) in self.vertices.iter().enumerate() {
            let vid = mesh.append_vertex(pos) as usize;
            if let Some(norms) = &mut mesh.vertex_normals
                && i < self.normals.len()
            {
                norms[vid] = self.normals[i];
            }
            if let Some(uvs) = &mut mesh.vertex_uvs
                && i < self.uvs.len()
            {
                uvs[vid] = self.uvs[i];
            }
        }
        for (i, &tri) in self.triangles.iter().enumerate() {
            let gid = self.triangle_polygon_ids.get(i).copied().unwrap_or(0);
            mesh.append_triangle(tri, gid);
        }
        mesh
    }
}

/// Planar circular disc generator matching UE 6 FDiscMeshGenerator.
#[derive(Debug, Clone)]
pub struct FDiscMeshGenerator {
    pub shape: FMeshShapeGenerator,
    pub radius: f64,
    pub normal: [f32; 3],
    pub indices_map: FIndex2i,
    pub angle_samples: usize,
    pub radial_samples: usize,
    pub start_angle_deg: f64,
    pub end_angle_deg: f64,
    pub single_polygroup: bool,
}

impl Default for FDiscMeshGenerator {
    /// Construct a unit disc generator with UE 6 defaults.
    fn default() -> Self {
        Self {
            shape: FMeshShapeGenerator::default(),
            radius: 1.0,
            normal: [0.0, 0.0, 1.0],
            indices_map: FIndex2i::new(0, 1),
            angle_samples: 10,
            radial_samples: 2,
            start_angle_deg: 0.0,
            end_angle_deg: 360.0,
            single_polygroup: true,
        }
    }
}

impl FDiscMeshGenerator {
    /// Map 2D disc coordinate `(x, y)` into 3D via `indices_map`.
    fn make_vertex(&self, x: f64, y: f64) -> [f64; 3] {
        let mut v = [0.0; 3];
        v[(self.indices_map.a as usize).min(2)] = x;
        v[(self.indices_map.b as usize).min(2)] = y;
        v
    }

    /// Generate the disc vertices, UVs, normals, and triangles matching UE 6 FDiscMeshGenerator::Generate.
    pub fn generate(&mut self) -> &FMeshShapeGenerator {
        let angle_nv = self.angle_samples.max(3);
        let radial_nv = self.radial_samples.max(1);
        let full_disc = (self.end_angle_deg - self.start_angle_deg) >= 359.999;
        let num_verts = angle_nv * radial_nv + 1;

        self.shape.vertices = vec![[0.0; 3]; num_verts];
        self.shape.uvs = vec![[0.5, 0.5]; num_verts];
        self.shape.normals = vec![self.normal; num_verts];
        self.shape.triangles.clear();
        self.shape.triangle_polygon_ids.clear();

        self.shape.vertices[0] = self.make_vertex(0.0, 0.0);
        let start_rad = self.start_angle_deg.to_radians();
        let denom = (angle_nv - usize::from(!full_disc)) as f64;
        let rad_step = (self.end_angle_deg - self.start_angle_deg).to_radians() / denom;
        let r_step = self.radius / radial_nv as f64;
        let uv_r_step = 0.5 / radial_nv as f64;

        for a_idx in 0..angle_nv {
            let angle = start_rad + rad_step * a_idx as f64;
            let (sin_a, cos_a) = angle.sin_cos();
            for r_idx in 1..=radial_nv {
                let vid = a_idx + 1 + (r_idx - 1) * angle_nv;
                let r = r_idx as f64 * r_step;
                self.shape.vertices[vid] = self.make_vertex(r * cos_a, r * sin_a);
                self.shape.uvs[vid] = [
                    (0.5 + cos_a * r_idx as f64 * uv_r_step) as f32,
                    (0.5 + sin_a * r_idx as f64 * uv_r_step) as f32,
                ];
            }
        }

        let mut poly_idx = 0i32;
        for a_idx in 0..(angle_nv - 1) {
            self.shape
                .triangles
                .push(FIndex3i::new(0, (a_idx + 2) as i32, (a_idx + 1) as i32));
            self.shape.triangle_polygon_ids.push(poly_idx);
            if !self.single_polygroup {
                poly_idx += 1;
            }
        }
        if full_disc {
            self.shape
                .triangles
                .push(FIndex3i::new(0, 1, angle_nv as i32));
            self.shape.triangle_polygon_ids.push(poly_idx);
            if !self.single_polygroup {
                poly_idx += 1;
            }
        }
        for r_idx in 0..(radial_nv - 1) {
            let inner = 1 + r_idx * angle_nv;
            let outer = inner + angle_nv;
            for a_idx in 0..(angle_nv - 1) {
                self.shape.triangles.push(FIndex3i::new(
                    (inner + a_idx) as i32,
                    (outer + a_idx + 1) as i32,
                    (outer + a_idx) as i32,
                ));
                self.shape.triangle_polygon_ids.push(poly_idx);
                self.shape.triangles.push(FIndex3i::new(
                    (inner + a_idx) as i32,
                    (inner + a_idx + 1) as i32,
                    (outer + a_idx + 1) as i32,
                ));
                self.shape.triangle_polygon_ids.push(poly_idx);
                if !self.single_polygroup {
                    poly_idx += 1;
                }
            }
            if full_disc {
                self.shape.triangles.push(FIndex3i::new(
                    (inner + angle_nv - 1) as i32,
                    outer as i32,
                    (outer + angle_nv - 1) as i32,
                ));
                self.shape.triangle_polygon_ids.push(poly_idx);
                self.shape.triangles.push(FIndex3i::new(
                    (inner + angle_nv - 1) as i32,
                    inner as i32,
                    outer as i32,
                ));
                self.shape.triangle_polygon_ids.push(poly_idx);
                if !self.single_polygroup {
                    poly_idx += 1;
                }
            }
        }
        &self.shape
    }
}

/// Annular punctured disc generator matching UE 6 FPuncturedDiscMeshGenerator.
#[derive(Debug, Clone)]
pub struct FPuncturedDiscMeshGenerator {
    pub base: FDiscMeshGenerator,
    pub hole_radius: f64,
}

impl Default for FPuncturedDiscMeshGenerator {
    /// Construct a punctured disc generator with default inner radius `0.5`.
    fn default() -> Self {
        Self {
            base: FDiscMeshGenerator::default(),
            hole_radius: 0.5,
        }
    }
}

impl FPuncturedDiscMeshGenerator {
    /// Generate an annular ring mesh between `hole_radius` and `base.radius`.
    pub fn generate(&mut self) -> &FMeshShapeGenerator {
        let angle_nv = self.base.angle_samples.max(3);
        let radial_nv = self.base.radial_samples.max(2);
        let full_disc = (self.base.end_angle_deg - self.base.start_angle_deg) >= 359.999;
        let num_verts = angle_nv * radial_nv;

        self.base.shape.vertices = vec![[0.0; 3]; num_verts];
        self.base.shape.uvs = vec![[0.5, 0.5]; num_verts];
        self.base.shape.normals = vec![self.base.normal; num_verts];
        self.base.shape.triangles.clear();
        self.base.shape.triangle_polygon_ids.clear();

        let start_rad = self.base.start_angle_deg.to_radians();
        let denom = (angle_nv - usize::from(!full_disc)) as f64;
        let rad_step = (self.base.end_angle_deg - self.base.start_angle_deg).to_radians() / denom;
        let r_step = (self.base.radius - self.hole_radius) / (radial_nv - 1) as f64;
        let uv_scale = 0.5 / self.base.radius.max(1.0e-12);

        for a_idx in 0..angle_nv {
            let angle = start_rad + rad_step * a_idx as f64;
            let (sin_a, cos_a) = angle.sin_cos();
            for r_idx in 0..radial_nv {
                let vid = a_idx + r_idx * angle_nv;
                let r = self.hole_radius + r_idx as f64 * r_step;
                self.base.shape.vertices[vid] = self.base.make_vertex(r * cos_a, r * sin_a);
                self.base.shape.uvs[vid] = [
                    (0.5 + cos_a * r * uv_scale) as f32,
                    (0.5 + sin_a * r * uv_scale) as f32,
                ];
            }
        }
        let mut poly_idx = 0i32;
        for r_idx in 0..(radial_nv - 1) {
            let inner = r_idx * angle_nv;
            let outer = inner + angle_nv;
            for a_idx in 0..(angle_nv - 1) {
                self.base.shape.triangles.push(FIndex3i::new(
                    (inner + a_idx) as i32,
                    (outer + a_idx + 1) as i32,
                    (outer + a_idx) as i32,
                ));
                self.base.shape.triangle_polygon_ids.push(poly_idx);
                self.base.shape.triangles.push(FIndex3i::new(
                    (inner + a_idx) as i32,
                    (inner + a_idx + 1) as i32,
                    (outer + a_idx + 1) as i32,
                ));
                self.base.shape.triangle_polygon_ids.push(poly_idx);
                if !self.base.single_polygroup {
                    poly_idx += 1;
                }
            }
            if full_disc {
                self.base.shape.triangles.push(FIndex3i::new(
                    (inner + angle_nv - 1) as i32,
                    outer as i32,
                    (outer + angle_nv - 1) as i32,
                ));
                self.base.shape.triangle_polygon_ids.push(poly_idx);
                self.base.shape.triangles.push(FIndex3i::new(
                    (inner + angle_nv - 1) as i32,
                    inner as i32,
                    outer as i32,
                ));
                self.base.shape.triangle_polygon_ids.push(poly_idx);
                if !self.base.single_polygroup {
                    poly_idx += 1;
                }
            }
        }
        &self.base.shape
    }
}
