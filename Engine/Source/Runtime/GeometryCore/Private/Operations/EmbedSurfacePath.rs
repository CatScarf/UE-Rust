use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_edits::FDynamicMeshEdits;
use crate::math_util::FMathd;

/// Element kind for a surface point matching UE 6 ESurfacePointType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ESurfacePointType {
    #[default]
    Vertex,
    Edge,
    Triangle,
}

/// Barycentric point located on a mesh vertex, edge, or triangle matching UE 6 FMeshSurfacePoint.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FMeshSurfacePoint {
    pub point_type: ESurfacePointType,
    pub element_id: i32,
    pub bary_coord: [f64; 3],
}

impl FMeshSurfacePoint {
    /// Construct a vertex surface point.
    pub fn vertex(vid: i32) -> Self {
        Self {
            point_type: ESurfacePointType::Vertex,
            element_id: vid,
            bary_coord: [1.0, 0.0, 0.0],
        }
    }

    /// Construct an edge surface point at parameter `t` in `[0, 1]`.
    pub fn edge(eid: i32, t: f64) -> Self {
        Self {
            point_type: ESurfacePointType::Edge,
            element_id: eid,
            bary_coord: [1.0 - t, t, 0.0],
        }
    }

    /// Construct a triangle surface point with barycentric weights `bary`.
    pub fn triangle(tid: i32, bary: [f64; 3]) -> Self {
        Self {
            point_type: ESurfacePointType::Triangle,
            element_id: tid,
            bary_coord: bary,
        }
    }

    /// Evaluate the 3D position of this surface point on `mesh`.
    pub fn pos(&self, mesh: &FDynamicMesh3) -> [f64; 3] {
        match self.point_type {
            ESurfacePointType::Vertex => mesh.get_vertex(self.element_id),
            ESurfacePointType::Edge => {
                if !mesh.is_edge(self.element_id) {
                    return [0.0; 3];
                }
                let e = mesh.edges[self.element_id as usize];
                let a = mesh.get_vertex(e.vert.a);
                let b = mesh.get_vertex(e.vert.b);
                FMathd::add3(
                    FMathd::scale3(a, self.bary_coord[0]),
                    FMathd::scale3(b, self.bary_coord[1]),
                )
            }
            ESurfacePointType::Triangle => {
                let tri = mesh.get_triangle(self.element_id);
                let a = mesh.get_vertex(tri.a);
                let b = mesh.get_vertex(tri.b);
                let c = mesh.get_vertex(tri.c);
                FMathd::add3(
                    FMathd::scale3(a, self.bary_coord[0]),
                    FMathd::add3(
                        FMathd::scale3(b, self.bary_coord[1]),
                        FMathd::scale3(c, self.bary_coord[2]),
                    ),
                )
            }
        }
    }
}

/// Surface path embedder matching UE 6 FMeshSurfacePath.
#[derive(Debug, Default, Clone)]
pub struct FMeshSurfacePath {
    pub path: Vec<FMeshSurfacePoint>,
    pub snap_element_threshold: f64,
}

impl FMeshSurfacePath {
    /// Snap a triangle surface point to a corner vertex or edge if within `snap_element_threshold`.
    pub fn refine_surface_point(
        &self,
        mesh: &FDynamicMesh3,
        pt: FMeshSurfacePoint,
    ) -> FMeshSurfacePoint {
        if pt.point_type != ESurfacePointType::Triangle || !mesh.is_triangle(pt.element_id) {
            return pt;
        }
        let pos = pt.pos(mesh);
        let thresh_sq = self.snap_element_threshold * self.snap_element_threshold;
        let tri = mesh.get_triangle(pt.element_id);
        let mut best_v = None;
        let mut best_d = f64::INFINITY;
        for vid in [tri.a, tri.b, tri.c] {
            let d = FMathd::sub3(pos, mesh.get_vertex(vid));
            let dsq = FMathd::dot3(d, d);
            if dsq <= thresh_sq && dsq < best_d {
                best_d = dsq;
                best_v = Some(vid);
            }
        }
        if let Some(vid) = best_v {
            return FMeshSurfacePoint::vertex(vid);
        }
        let te = mesh.get_tri_edges(pt.element_id);
        let mut best_edge = None;
        let mut best_ed = f64::INFINITY;
        for c in 0..3 {
            let eid = te.get(c);
            if !mesh.is_edge(eid) {
                continue;
            }
            let e = mesh.edges[eid as usize];
            let a = mesh.get_vertex(e.vert.a);
            let b = mesh.get_vertex(e.vert.b);
            let ab = FMathd::sub3(b, a);
            let len_sq = FMathd::dot3(ab, ab);
            let t = if len_sq > FMathd::ZERO_TOLERANCE {
                (FMathd::dot3(FMathd::sub3(pos, a), ab) / len_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let proj = FMathd::add3(a, FMathd::scale3(ab, t));
            let d = FMathd::sub3(pos, proj);
            let dsq = FMathd::dot3(d, d);
            if dsq <= thresh_sq && dsq < best_ed {
                best_ed = dsq;
                best_edge = Some((eid, t));
            }
        }
        if let Some((eid, t)) = best_edge {
            return FMeshSurfacePoint::edge(eid, t);
        }
        pt
    }

    /// Embed all edge and triangle waypoints in `self.path` into `mesh` topology via edge splits and triangle pokes.
    pub fn embed_simple_path(&self, mesh: &mut FDynamicMesh3) -> Vec<i32> {
        let mut embedded_verts = Vec::new();
        for &raw_pt in &self.path {
            let pt = self.refine_surface_point(mesh, raw_pt);
            match pt.point_type {
                ESurfacePointType::Vertex => {
                    if mesh.is_vertex(pt.element_id) {
                        embedded_verts.push(pt.element_id);
                    }
                }
                ESurfacePointType::Edge => {
                    if let Some(info) =
                        FDynamicMeshEdits::split_edge(mesh, pt.element_id, pt.bary_coord[1])
                    {
                        embedded_verts.push(info.new_vertex);
                    }
                }
                ESurfacePointType::Triangle => {
                    if let Some(info) =
                        FDynamicMeshEdits::poke_triangle(mesh, pt.element_id, pt.bary_coord)
                    {
                        embedded_verts.push(info.new_vertex);
                    }
                }
            }
        }
        embedded_verts
    }
}
