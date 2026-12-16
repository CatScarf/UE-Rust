use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_queries::FDynamicMeshQueries;
use crate::index_util::{FIndex2i, INVALID_ID};
use crate::math_util::{FAxisAlignedBox3d, FMathd};

/// Closed loop of connected mesh vertices and edges matching UE 6 FEdgeLoop.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FEdgeLoop {
    pub vertices: Vec<i32>,
    pub edges: Vec<i32>,
    pub bowtie_vertices: Vec<i32>,
    pub bowties_calculated: bool,
}

impl FEdgeLoop {
    /// Initialize from explicit vertex, edge, and optional bowtie lists.
    pub fn initialize(
        vertices: Vec<i32>,
        edges: Vec<i32>,
        bowtie_vertices: Option<Vec<i32>>,
    ) -> Self {
        Self {
            vertices,
            edges,
            bowties_calculated: bowtie_vertices.is_some(),
            bowtie_vertices: bowtie_vertices.unwrap_or_default(),
        }
    }

    /// Reconstruct ordered loop vertices from an ordered cycle of `edges` on `mesh`.
    pub fn from_edges(mesh: &FDynamicMesh3, edges: Vec<i32>) -> Self {
        let n = edges.len();
        if n == 0 {
            return Self::default();
        }
        let mut vertices = vec![INVALID_ID; n];
        let start_ev = mesh.edges[edges[0] as usize].vert;
        let mut prev_ev = start_ev;
        for i in 1..n {
            let next_ev = mesh.edges[edges[i] as usize].vert;
            vertices[i] = find_shared_edge_vtx(prev_ev, next_ev);
            prev_ev = next_ev;
        }
        if n > 1 {
            vertices[0] = find_edge_other_vtx(start_ev, vertices[1]);
        } else {
            vertices[0] = start_ev.a;
        }
        Self {
            vertices,
            edges,
            bowtie_vertices: Vec::new(),
            bowties_calculated: false,
        }
    }

    /// Build a closed edge loop from an ordered list of vertices on `mesh`.
    pub fn from_vertices(
        mesh: &FDynamicMesh3,
        vertices: Vec<i32>,
        auto_orient: bool,
    ) -> Option<Self> {
        let n = vertices.len();
        if n < 2 {
            return None;
        }
        let mut edges = Vec::with_capacity(n);
        for i in 0..n {
            let a = vertices[i];
            let b = vertices[(i + 1) % n];
            let eid = mesh.find_edge(a, b);
            if eid == INVALID_ID {
                return None;
            }
            edges.push(eid);
        }
        let mut loop_val = Self {
            vertices,
            edges,
            bowtie_vertices: Vec::new(),
            bowties_calculated: false,
        };
        if auto_orient {
            loop_val.set_correct_orientation(mesh);
        }
        Some(loop_val)
    }

    /// Reverse vertex and edge traversal order in place.
    pub fn reverse(&mut self) {
        self.vertices.reverse();
        self.edges.reverse();
        if !self.edges.is_empty() {
            self.edges.rotate_right(1);
        }
    }

    /// Compute the bounding box of all vertices in this loop.
    pub fn get_bounds(&self, mesh: &FDynamicMesh3) -> FAxisAlignedBox3d {
        let mut box3 = FAxisAlignedBox3d::empty();
        for &vid in &self.vertices {
            box3.contain(mesh.get_vertex(vid));
        }
        box3
    }

    /// Return total perimeter length of this closed edge loop.
    pub fn get_perimeter(&self, mesh: &FDynamicMesh3) -> f64 {
        let n = self.vertices.len();
        let mut len = 0.0;
        for i in 0..n {
            let d = FMathd::sub3(
                mesh.get_vertex(self.vertices[(i + 1) % n]),
                mesh.get_vertex(self.vertices[i]),
            );
            len += FMathd::dot3(d, d).sqrt();
        }
        len
    }

    /// Orient loop to agree with boundary triangle winding when it contains a boundary edge.
    pub fn set_correct_orientation(&mut self, mesh: &FDynamicMesh3) -> bool {
        let n = self.edges.len();
        for i in 0..n {
            let eid = self.edges[i];
            if FDynamicMeshQueries::is_boundary_edge(mesh, eid) {
                let a = self.vertices[i];
                let b = self.vertices[(i + 1) % n];
                let oriented = oriented_boundary_edge(mesh, eid);
                if oriented == (b, a) {
                    self.reverse();
                    return true;
                }
                return false;
            }
        }
        false
    }

    /// Return true when every edge in this loop is an interior (non-boundary) edge.
    pub fn is_internal_loop(&self, mesh: &FDynamicMesh3) -> bool {
        self.edges
            .iter()
            .all(|&eid| !FDynamicMeshQueries::is_boundary_edge(mesh, eid))
    }

    /// Return true when every edge in this loop is a boundary edge.
    pub fn is_boundary_loop(&self, mesh: &FDynamicMesh3) -> bool {
        self.edges
            .iter()
            .all(|&eid| FDynamicMeshQueries::is_boundary_edge(mesh, eid))
    }

    /// Return the index of `vertex_id` in `self.vertices`, or `-1`.
    pub fn find_vertex_index(&self, vertex_id: i32) -> i32 {
        self.vertices
            .iter()
            .position(|&v| v == vertex_id)
            .map_or(-1, |idx| idx as i32)
    }

    /// Return the 3D positions along this loop.
    pub fn get_vertices(&self, mesh: &FDynamicMesh3) -> Vec<[f64; 3]> {
        self.vertices.iter().map(|&v| mesh.get_vertex(v)).collect()
    }
}

/// Return the directed `(a, b)` endpoints of boundary edge `eid` matching its incident triangle winding.
pub(crate) fn oriented_boundary_edge(mesh: &FDynamicMesh3, eid: i32) -> (i32, i32) {
    let e = mesh.edges[eid as usize];
    let tri = mesh.get_triangle(e.tri.a);
    let (a, b) = (e.vert.a, e.vert.b);
    if (tri.a == a && tri.b == b) || (tri.b == a && tri.c == b) || (tri.c == a && tri.a == b) {
        (a, b)
    } else {
        (b, a)
    }
}

/// Return the shared vertex between two edges, or `INVALID_ID`.
pub(crate) fn find_shared_edge_vtx(e0: FIndex2i, e1: FIndex2i) -> i32 {
    if e0.a == e1.a || e0.a == e1.b {
        e0.a
    } else if e0.b == e1.a || e0.b == e1.b {
        e0.b
    } else {
        INVALID_ID
    }
}

/// Return the endpoint of `e` different from `v`, or `INVALID_ID`.
pub(crate) fn find_edge_other_vtx(e: FIndex2i, v: i32) -> i32 {
    if e.a == v {
        e.b
    } else if e.b == v {
        e.a
    } else {
        INVALID_ID
    }
}
