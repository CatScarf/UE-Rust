use crate::generators_disc_mesh_generator::FMeshShapeGenerator;
use crate::index_util::{FIndex2i, FIndex3i};

/// Subdivided rectangular grid generator matching UE 6 FRectangleMeshGenerator.
#[derive(Debug, Clone)]
pub struct FRectangleMeshGenerator {
    pub shape: FMeshShapeGenerator,
    pub origin: [f64; 3],
    pub width: f64,
    pub height: f64,
    pub width_vertex_count: usize,
    pub height_vertex_count: usize,
    pub normal: [f32; 3],
    pub indices_map: FIndex2i,
    pub scale_uv_by_aspect_ratio: bool,
    pub single_polygroup: bool,
}

impl Default for FRectangleMeshGenerator {
    /// Construct a 10x10 rectangle generator with 8x8 vertices matching UE 6 defaults.
    fn default() -> Self {
        Self {
            shape: FMeshShapeGenerator::default(),
            origin: [0.0; 3],
            width: 10.0,
            height: 10.0,
            width_vertex_count: 8,
            height_vertex_count: 8,
            normal: [0.0, 0.0, 1.0],
            indices_map: FIndex2i::new(0, 1),
            scale_uv_by_aspect_ratio: true,
            single_polygroup: true,
        }
    }
}

impl FRectangleMeshGenerator {
    /// Generate the subdivided planar rectangle mesh.
    pub fn generate(&mut self) -> &FMeshShapeGenerator {
        let w_nv = self.width_vertex_count.max(2);
        let h_nv = self.height_vertex_count.max(2);
        self.shape = FMeshShapeGenerator::default();

        let ax = (self.indices_map.a as usize).min(2);
        let ay = (self.indices_map.b as usize).min(2);
        let (mut uv_right, mut uv_top) = (1.0f32, 1.0f32);
        if self.scale_uv_by_aspect_ratio && (self.width - self.height).abs() > 1.0e-9 {
            if self.width > self.height {
                uv_top = (self.height / self.width) as f32;
            } else {
                uv_right = (self.width / self.height) as f32;
            }
        }

        for yi in 0..h_nv {
            let ty = yi as f64 / (h_nv - 1) as f64;
            let py = (ty - 0.5) * self.height;
            for xi in 0..w_nv {
                let tx = xi as f64 / (w_nv - 1) as f64;
                let px = (tx - 0.5) * self.width;
                let mut v = self.origin;
                v[ax] += px;
                v[ay] += py;
                self.shape.vertices.push(v);
                self.shape
                    .uvs
                    .push([(tx as f32) * uv_right, (ty as f32) * uv_top]);
                self.shape.normals.push(self.normal);
            }
        }

        let mut poly_idx = 0i32;
        for y0 in 0..(h_nv - 1) {
            for x0 in 0..(w_nv - 1) {
                let i00 = (y0 * w_nv + x0) as i32;
                let i10 = ((y0 + 1) * w_nv + x0) as i32;
                let i01 = i00 + 1;
                let i11 = i10 + 1;
                self.shape.triangles.push(FIndex3i::new(i00, i11, i01));
                self.shape.triangle_polygon_ids.push(poly_idx);
                self.shape.triangles.push(FIndex3i::new(i00, i10, i11));
                self.shape.triangle_polygon_ids.push(poly_idx);
                if !self.single_polygroup {
                    poly_idx += 1;
                }
            }
        }
        &self.shape
    }
}

/// Rounded-corner rectangle generator matching UE 6 FRoundedRectangleMeshGenerator.
#[derive(Debug, Clone)]
pub struct FRoundedRectangleMeshGenerator {
    pub base: FRectangleMeshGenerator,
    pub radius: f64,
    pub angle_samples: usize,
}

impl Default for FRoundedRectangleMeshGenerator {
    /// Construct a rounded rectangle generator with default corner radius `1.0`.
    fn default() -> Self {
        Self {
            base: FRectangleMeshGenerator::default(),
            radius: 1.0,
            angle_samples: 16,
        }
    }
}

impl FRoundedRectangleMeshGenerator {
    /// Generate the perimeter contour and triangle fan of a rounded rectangle.
    pub fn generate(&mut self) -> &FMeshShapeGenerator {
        let segs = self.angle_samples.max(2);
        let r = self.radius.max(0.0);
        let hw = 0.5 * self.base.width;
        let hh = 0.5 * self.base.height;
        let centers = [
            (hw, hh, 0.0, std::f64::consts::FRAC_PI_2),
            (-hw, hh, std::f64::consts::FRAC_PI_2, std::f64::consts::PI),
            (-hw, -hh, std::f64::consts::PI, 1.5 * std::f64::consts::PI),
            (hw, -hh, 1.5 * std::f64::consts::PI, std::f64::consts::TAU),
        ];
        self.base.shape = FMeshShapeGenerator::default();
        self.base.shape.vertices.push(self.base.origin);
        self.base.shape.uvs.push([0.5, 0.5]);
        self.base.shape.normals.push(self.base.normal);
        let ax = (self.base.indices_map.a as usize).min(2);
        let ay = (self.base.indices_map.b as usize).min(2);
        let tot_w = (self.base.width + 2.0 * r).max(1.0e-12);
        let tot_h = (self.base.height + 2.0 * r).max(1.0e-12);

        for &(cx, cy, a0, a1) in &centers {
            for k in 0..=segs {
                let t = k as f64 / segs as f64;
                let ang = a0 + (a1 - a0) * t;
                let px = cx + r * ang.cos();
                let py = cy + r * ang.sin();
                let mut v = self.base.origin;
                v[ax] += px;
                v[ay] += py;
                self.base.shape.vertices.push(v);
                self.base
                    .shape
                    .uvs
                    .push([((px / tot_w) + 0.5) as f32, ((py / tot_h) + 0.5) as f32]);
                self.base.shape.normals.push(self.base.normal);
            }
        }
        let ring_count = self.base.shape.vertices.len() - 1;
        for i in 0..ring_count {
            let v0 = (i + 1) as i32;
            let v1 = ((i + 1) % ring_count + 1) as i32;
            self.base.shape.triangles.push(FIndex3i::new(0, v0, v1));
            self.base.shape.triangle_polygon_ids.push(0);
        }
        &self.base.shape
    }
}
