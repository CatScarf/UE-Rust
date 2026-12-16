use crate::generators_disc_mesh_generator::FMeshShapeGenerator;
use crate::index_util::FIndex3i;

/// 2D stroke/ribbon generator along a polyline or closed polygon matching UE 6 FPolygonEdgeMeshGenerator.
#[derive(Debug, Clone)]
pub struct FPolygonEdgeMeshGenerator {
    pub shape: FMeshShapeGenerator,
    pub path: Vec<[f64; 2]>,
    pub width: f64,
    pub closed: bool,
    pub normal: [f32; 3],
}

impl Default for FPolygonEdgeMeshGenerator {
    /// Construct a polygon edge ribbon generator with default width `1.0`.
    fn default() -> Self {
        Self {
            shape: FMeshShapeGenerator::default(),
            path: Vec::new(),
            width: 1.0,
            closed: false,
            normal: [0.0, 0.0, 1.0],
        }
    }
}

impl FPolygonEdgeMeshGenerator {
    /// Offset each vertex of `self.path` by `+/- 0.5 * width` along mitered normals and triangulate the ribbon.
    pub fn generate(&mut self) -> &FMeshShapeGenerator {
        self.shape = FMeshShapeGenerator::default();
        let n = self.path.len();
        if n < 2 {
            return &self.shape;
        }
        let half_w = 0.5 * self.width;
        let mut arc_len = 0.0;
        for i in 0..n {
            let p = self.path[i];
            if i > 0 {
                let dx = p[0] - self.path[i - 1][0];
                let dy = p[1] - self.path[i - 1][1];
                arc_len += (dx * dx + dy * dy).sqrt();
            }
            let dir = vertex_tangent(&self.path, i, self.closed);
            let perp = [-dir[1], dir[0]];
            let left = [p[0] + perp[0] * half_w, p[1] + perp[1] * half_w, 0.0];
            let right = [p[0] - perp[0] * half_w, p[1] - perp[1] * half_w, 0.0];
            self.shape.vertices.push(left);
            self.shape.vertices.push(right);
            self.shape.uvs.push([0.0, arc_len as f32]);
            self.shape.uvs.push([1.0, arc_len as f32]);
            self.shape.normals.push(self.normal);
            self.shape.normals.push(self.normal);
        }
        let segs = if self.closed { n } else { n - 1 };
        for i in 0..segs {
            let j = (i + 1) % n;
            let l0 = (2 * i) as i32;
            let r0 = l0 + 1;
            let l1 = (2 * j) as i32;
            let r1 = l1 + 1;
            self.shape.triangles.push(FIndex3i::new(l0, r0, r1));
            self.shape.triangle_polygon_ids.push(i as i32);
            self.shape.triangles.push(FIndex3i::new(l0, r1, l1));
            self.shape.triangle_polygon_ids.push(i as i32);
        }
        &self.shape
    }
}

/// Compute unit mitered tangent at vertex `i` of a 2D polyline.
fn vertex_tangent(path: &[[f64; 2]], i: usize, closed: bool) -> [f64; 2] {
    let n = path.len();
    let prev = if i > 0 {
        Some(path[i - 1])
    } else if closed {
        Some(path[n - 1])
    } else {
        None
    };
    let next = if i + 1 < n {
        Some(path[i + 1])
    } else if closed {
        Some(path[0])
    } else {
        None
    };
    let (dx, dy) = match (prev, next) {
        (Some(a), Some(b)) => (b[0] - a[0], b[1] - a[1]),
        (None, Some(b)) => (b[0] - path[i][0], b[1] - path[i][1]),
        (Some(a), None) => (path[i][0] - a[0], path[i][1] - a[1]),
        (None, None) => (1.0, 0.0),
    };
    let len = (dx * dx + dy * dy).sqrt();
    if len > 1.0e-12 {
        [dx / len, dy / len]
    } else {
        [1.0, 0.0]
    }
}
