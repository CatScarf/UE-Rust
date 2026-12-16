use crate::dynamic_mesh3::{FDynamicMesh3, FDynamicMeshEdge};
use crate::index_util::{FIndex2i, FIndex3i, INVALID_ID};

/// Sorted half-edge entry used by FDynamicMeshBulkEdit::build_topology.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FSortEdge {
    half_edge_index: usize,
    vtx_a: i32,
    vtx_b: i32,
}

/// Bulk builder that constructs dense FDynamicMesh3 buffers and rebuilds topology in O(E log E) matching UE 6 FDynamicMeshBulkEdit.
pub struct FDynamicMeshBulkEdit<'a> {
    pub mesh: &'a mut FDynamicMesh3,
    pub build_edge_lists: bool,
}

impl<'a> FDynamicMeshBulkEdit<'a> {
    /// Construct a bulk-edit wrapper over `mesh`.
    pub fn new(mesh: &'a mut FDynamicMesh3, build_edge_lists: bool) -> Self {
        Self {
            mesh,
            build_edge_lists,
        }
    }

    /// Pre-allocate dense vertex, triangle, and edge arrays matching UE 6 FDynamicMeshBulkEdit::Initialize.
    pub fn initialize(&mut self, vertex_count: usize, triangle_count: usize, edge_count: usize) {
        *self.mesh = FDynamicMesh3::default();
        self.mesh.vertices = vec![[0.0; 3]; vertex_count];
        self.mesh.vertex_valid = vec![true; vertex_count];
        self.mesh.vertex_count = vertex_count;
        self.mesh.triangles = vec![FIndex3i::invalid(); triangle_count];
        self.mesh.triangle_valid = vec![true; triangle_count];
        self.mesh.triangle_count = triangle_count;
        self.mesh.triangle_edges = vec![FIndex3i::invalid(); triangle_count];
        self.mesh.edges = vec![FDynamicMeshEdge::default(); edge_count];
        self.mesh.edge_valid = vec![true; edge_count];
        self.mesh.edge_count = edge_count;
    }

    /// Finalize edge topology and optional vertex-edge adjacency lists.
    pub fn finalize(&mut self) {
        if self.mesh.edges.is_empty() && !self.mesh.triangles.is_empty() {
            self.build_topology();
        }
        if self.build_edge_lists && self.mesh.vertex_edge_lists.size() == 0 {
            self.build_edge_lists();
        }
    }

    /// Sort all triangle half-edges and pair adjacent matching endpoints into manifold edges.
    pub fn build_topology(&mut self) {
        let num_half_edges = self.mesh.triangles.len() * 3;
        let mut sorted = Vec::with_capacity(num_half_edges);
        for i in 0..num_half_edges {
            let tri = self.mesh.triangles[i / 3];
            let v0 = tri.get(i % 3);
            let v1 = tri.get((i + 1) % 3);
            let (vtx_a, vtx_b) = if v0 < v1 { (v0, v1) } else { (v1, v0) };
            sorted.push(FSortEdge {
                half_edge_index: i,
                vtx_a,
                vtx_b,
            });
        }
        sorted.sort_by(|a, b| a.vtx_a.cmp(&b.vtx_a).then(a.vtx_b.cmp(&b.vtx_b)));

        let mut num_edges = 0usize;
        let mut hid = 0usize;
        while hid < num_half_edges {
            num_edges += 1;
            if hid + 1 < num_half_edges
                && sorted[hid].vtx_a == sorted[hid + 1].vtx_a
                && sorted[hid].vtx_b == sorted[hid + 1].vtx_b
            {
                hid += 2;
            } else {
                hid += 1;
            }
        }

        self.mesh.edges = vec![FDynamicMeshEdge::default(); num_edges];
        self.mesh.edge_valid = vec![true; num_edges];
        self.mesh.edge_count = num_edges;
        self.mesh.triangle_edges = vec![FIndex3i::invalid(); self.mesh.triangles.len()];

        let mut edge_idx = 0usize;
        let mut hid = 0usize;
        while hid < num_half_edges {
            if hid + 1 < num_half_edges
                && sorted[hid].vtx_a == sorted[hid + 1].vtx_a
                && sorted[hid].vtx_b == sorted[hid + 1].vtx_b
            {
                let h0 = sorted[hid].half_edge_index;
                let h1 = sorted[hid + 1].half_edge_index;
                let t0 = h0 / 3;
                let t1 = h1 / 3;
                let v0 = self.mesh.triangles[t0].get(h0 % 3);
                let v1 = self.mesh.triangles[t0].get((h0 + 1) % 3);
                self.mesh.edges[edge_idx] = FDynamicMeshEdge {
                    vert: FIndex2i::new(v0, v1).sorted(),
                    tri: FIndex2i::new(t0 as i32, t1 as i32),
                };
                set_tri_edge(&mut self.mesh.triangle_edges[t0], h0 % 3, edge_idx as i32);
                set_tri_edge(&mut self.mesh.triangle_edges[t1], h1 % 3, edge_idx as i32);
                hid += 2;
            } else {
                let h = sorted[hid].half_edge_index;
                let t = h / 3;
                let v0 = self.mesh.triangles[t].get(h % 3);
                let v1 = self.mesh.triangles[t].get((h + 1) % 3);
                self.mesh.edges[edge_idx] = FDynamicMeshEdge {
                    vert: FIndex2i::new(v0, v1).sorted(),
                    tri: FIndex2i::new(t as i32, INVALID_ID),
                };
                set_tri_edge(&mut self.mesh.triangle_edges[t], h % 3, edge_idx as i32);
                hid += 1;
            }
            edge_idx += 1;
        }
        self.mesh.topology_timestamp += 1;
    }

    /// Populate per-vertex edge adjacency lists from the mesh edge table.
    pub fn build_edge_lists(&mut self) {
        self.mesh.vertex_edge_lists.resize(self.mesh.vertices.len());
        for (edge_idx, edge) in self.mesh.edges.iter().enumerate() {
            if self.mesh.edge_valid[edge_idx] {
                if edge.vert.a >= 0 {
                    self.mesh
                        .vertex_edge_lists
                        .insert(edge.vert.a as usize, edge_idx as i32);
                }
                if edge.vert.b >= 0 {
                    self.mesh
                        .vertex_edge_lists
                        .insert(edge.vert.b as usize, edge_idx as i32);
                }
            }
        }
    }
}

/// Write component `idx` (`0..=2`) of an FIndex3i triple.
fn set_tri_edge(tri: &mut FIndex3i, idx: usize, val: i32) {
    match idx {
        0 => tri.a = val,
        1 => tri.b = val,
        _ => tri.c = val,
    }
}
