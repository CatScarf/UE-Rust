use crate::generators_disc_mesh_generator::FMeshShapeGenerator;
use crate::index_util::FIndex2i;
use crate::polygon_triangulation::triangulate_simple_polygon_2d;

/// Triangulates a simple 2D polygon into a planar 3D mesh matching UE 6 FPlanarPolygonMeshGenerator.
#[derive(Debug, Clone)]
pub struct FPlanarPolygonMeshGenerator {
    pub shape: FMeshShapeGenerator,
    pub polygon: Vec<[f64; 2]>,
    pub normal: [f32; 3],
    pub indices_map: FIndex2i,
}

impl Default for FPlanarPolygonMeshGenerator {
    /// Construct a planar polygon generator aligned to XY.
    fn default() -> Self {
        Self {
            shape: FMeshShapeGenerator::default(),
            polygon: Vec::new(),
            normal: [0.0, 0.0, 1.0],
            indices_map: FIndex2i::new(0, 1),
        }
    }
}

impl FPlanarPolygonMeshGenerator {
    /// Replace the input 2D polygon boundary vertices.
    pub fn set_polygon(&mut self, verts: Vec<[f64; 2]>) {
        self.polygon = verts;
    }

    /// Triangulate `self.polygon` and populate the 3D shape buffers matching UE 6 Generate.
    pub fn generate(&mut self) -> &FMeshShapeGenerator {
        self.shape = FMeshShapeGenerator::default();
        if self.polygon.len() < 3 {
            return &self.shape;
        }
        let tris = triangulate_simple_polygon_2d(&self.polygon, false);
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for &[x, y] in &self.polygon {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        let uv_scale = (max_x - min_x).max(max_y - min_y).max(1.0e-12);
        let ax = (self.indices_map.a as usize).min(2);
        let ay = (self.indices_map.b as usize).min(2);
        for &[x, y] in &self.polygon {
            let mut v = [0.0; 3];
            v[ax] = x;
            v[ay] = y;
            self.shape.vertices.push(v);
            self.shape.uvs.push([
                ((x - min_x) / uv_scale) as f32,
                ((y - min_y) / uv_scale) as f32,
            ]);
            self.shape.normals.push(self.normal);
        }
        for tri in tris {
            self.shape.triangles.push(tri);
            self.shape.triangle_polygon_ids.push(0);
        }
        &self.shape
    }
}
