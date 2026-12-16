use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_queries::FDynamicMeshQueries;
use crate::edge_loop::{find_edge_other_vtx, find_shared_edge_vtx, oriented_boundary_edge};
use crate::index_util::INVALID_ID;
use crate::math_util::{FAxisAlignedBox3d, FMathd};

/// Open chain of connected mesh vertices (`N + 1`) and edges (`N`) matching UE 6 FEdgeSpan.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FEdgeSpan {
    pub vertices: Vec<i32>,
    pub edges: Vec<i32>,
    pub bowtie_vertices: Vec<i32>,
    pub bowties_calculated: bool,
}

impl FEdgeSpan {
    /// Initialize an open span from explicit vertex, edge, and optional bowtie lists.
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

    /// Reconstruct ordered span vertices from an ordered chain of `edges` on `mesh`.
    pub fn from_edges(mesh: &FDynamicMesh3, edges: Vec<i32>) -> Self {
        let n = edges.len();
        if n == 0 {
            return Self::default();
        }
        let mut vertices = vec![INVALID_ID; n + 1];
        let start_ev = mesh.edges[edges[0] as usize].vert;
        if n > 1 {
            let mut prev_ev = start_ev;
            for i in 1..n {
                let next_ev = mesh.edges[edges[i] as usize].vert;
                vertices[i] = find_shared_edge_vtx(prev_ev, next_ev);
                prev_ev = next_ev;
            }
            vertices[0] = find_edge_other_vtx(start_ev, vertices[1]);
            vertices[n] = find_edge_other_vtx(prev_ev, vertices[n - 1]);
        } else {
            vertices[0] = start_ev.a;
            vertices[1] = start_ev.b;
        }
        Self {
            vertices,
            edges,
            bowtie_vertices: Vec::new(),
            bowties_calculated: false,
        }
    }

    /// Build an open edge span from an ordered sequence of `vertices` on `mesh`.
    pub fn from_vertices(
        mesh: &FDynamicMesh3,
        vertices: Vec<i32>,
        auto_orient: bool,
    ) -> Option<Self> {
        if vertices.len() < 2 {
            return None;
        }
        let mut edges = Vec::with_capacity(vertices.len() - 1);
        for pair in vertices.windows(2) {
            let eid = mesh.find_edge(pair[0], pair[1]);
            if eid == INVALID_ID {
                return None;
            }
            edges.push(eid);
        }
        let mut span = Self {
            vertices,
            edges,
            bowtie_vertices: Vec::new(),
            bowties_calculated: false,
        };
        if auto_orient {
            span.set_correct_orientation(mesh);
        }
        Some(span)
    }

    /// Reverse vertex and edge traversal order in place.
    pub fn reverse(&mut self) {
        self.vertices.reverse();
        self.edges.reverse();
    }

    /// Compute the bounding box of all vertices in this span.
    pub fn get_bounds(&self, mesh: &FDynamicMesh3) -> FAxisAlignedBox3d {
        let mut box3 = FAxisAlignedBox3d::empty();
        for &vid in &self.vertices {
            box3.contain(mesh.get_vertex(vid));
        }
        box3
    }

    /// Extract the 3D polyline positions along this span.
    pub fn get_polyline(&self, mesh: &FDynamicMesh3) -> Vec<[f64; 3]> {
        self.vertices.iter().map(|&v| mesh.get_vertex(v)).collect()
    }

    /// Return the total arc length of this span.
    pub fn get_length(&self, mesh: &FDynamicMesh3) -> f64 {
        self.vertices
            .windows(2)
            .map(|w| {
                let d = FMathd::sub3(mesh.get_vertex(w[1]), mesh.get_vertex(w[0]));
                FMathd::dot3(d, d).sqrt()
            })
            .sum()
    }

    /// Orient span to agree with boundary winding when it contains a boundary edge.
    pub fn set_correct_orientation(&mut self, mesh: &FDynamicMesh3) -> bool {
        for (i, &eid) in self.edges.iter().enumerate() {
            if FDynamicMeshQueries::is_boundary_edge(mesh, eid) {
                let a = self.vertices[i];
                let b = self.vertices[i + 1];
                if oriented_boundary_edge(mesh, eid) == (b, a) {
                    self.reverse();
                    return true;
                }
                return false;
            }
        }
        false
    }

    /// Return true when every edge in this span is an interior edge.
    pub fn is_internal_span(&self, mesh: &FDynamicMesh3) -> bool {
        self.edges
            .iter()
            .all(|&eid| !FDynamicMeshQueries::is_boundary_edge(mesh, eid))
    }

    /// Return true when every edge in this span is a boundary edge.
    pub fn is_boundary_span(&self, mesh: &FDynamicMesh3) -> bool {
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
}
