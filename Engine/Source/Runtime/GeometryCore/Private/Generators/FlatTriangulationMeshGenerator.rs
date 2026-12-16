use crate::generators_disc_mesh_generator::FMeshShapeGenerator;
use crate::index_util::{FIndex2i, FIndex3i};

/// Lifts a pre-triangulated 2D vertex/triangle list into a 3D planar mesh matching UE 6 FFlatTriangulationMeshGenerator.
#[derive(Debug, Clone)]
pub struct FFlatTriangulationMeshGenerator {
    pub shape: FMeshShapeGenerator,
    pub vertices_2d: Vec<[f64; 2]>,
    pub triangles_2d: Vec<FIndex3i>,
    pub triangles_2d_polygroups: Vec<i32>,
    pub normal: [f32; 3],
    pub indices_map: FIndex2i,
}

impl Default for FFlatTriangulationMeshGenerator {
    /// Construct a flat triangulation generator aligned to the XY plane.
    fn default() -> Self {
        Self {
            shape: FMeshShapeGenerator::default(),
            vertices_2d: Vec::new(),
            triangles_2d: Vec::new(),
            triangles_2d_polygroups: Vec::new(),
            normal: [0.0, 0.0, 1.0],
            indices_map: FIndex2i::new(0, 1),
        }
    }
}

impl FFlatTriangulationMeshGenerator {
    /// Generate the 3D planar mesh with normalized UVs and constant normals.
    pub fn generate(&mut self) -> &FMeshShapeGenerator {
        let num_verts = self.vertices_2d.len();
        self.shape = FMeshShapeGenerator::default();
        if num_verts < 3 {
            return &self.shape;
        }
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for &[x, y] in &self.vertices_2d {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        let uv_scale = (max_x - min_x).max(max_y - min_y).max(1.0e-12);
        let ax = (self.indices_map.a as usize).min(2);
        let ay = (self.indices_map.b as usize).min(2);
        for &[x, y] in &self.vertices_2d {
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
        for (i, &tri) in self.triangles_2d.iter().enumerate() {
            self.shape.triangles.push(tri);
            self.shape
                .triangle_polygon_ids
                .push(self.triangles_2d_polygroups.get(i).copied().unwrap_or(0));
        }
        &self.shape
    }
}
