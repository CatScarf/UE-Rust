use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_queries::FDynamicMeshQueries;
use crate::edge_loop::{FEdgeLoop, oriented_boundary_edge};
use crate::edge_span::FEdgeSpan;
use crate::index_util::{FIndex2i, INVALID_ID};

/// Extracts closed boundary edge loops and open boundary spans from an FDynamicMesh3 matching UE 6 FMeshBoundaryLoops.
#[derive(Debug, Default, Clone)]
pub struct FMeshBoundaryLoops {
    pub loops: Vec<FEdgeLoop>,
    pub spans: Vec<FEdgeSpan>,
    pub saw_open_spans: bool,
    pub fell_back_to_spans_on_failure: bool,
}

impl FMeshBoundaryLoops {
    /// Extract all boundary loops and spans of `mesh` matching UE 6 FMeshBoundaryLoops::Compute.
    pub fn compute(&mut self, mesh: &FDynamicMesh3) -> bool {
        self.compute_filtered(mesh, |_| true)
    }

    /// Extract boundary loops and spans over boundary edges passing `edge_filter`.
    pub fn compute_filtered<F>(&mut self, mesh: &FDynamicMesh3, mut edge_filter: F) -> bool
    where
        F: FnMut(i32) -> bool,
    {
        self.loops.clear();
        self.spans.clear();
        self.saw_open_spans = false;
        self.fell_back_to_spans_on_failure = false;

        if FDynamicMeshQueries::is_closed(mesh) {
            return true;
        }
        let ne = mesh.max_edge_id().max(0) as usize;
        let mut used_edge = vec![false; ne];

        for eid in 0..mesh.max_edge_id() {
            if !mesh.is_edge(eid)
                || used_edge[eid as usize]
                || !FDynamicMeshQueries::is_boundary_edge(mesh, eid)
            {
                continue;
            }
            if !edge_filter(eid) {
                used_edge[eid as usize] = true;
                continue;
            }
            let mut loop_edges = vec![eid];
            let mut loop_verts = Vec::new();
            let mut bowties = Vec::new();
            used_edge[eid as usize] = true;

            let (start_a, mut cur_b) = oriented_boundary_edge(mesh, eid);
            loop_verts.push(start_a);

            let mut closed = false;
            let mut open_span = false;
            loop {
                if cur_b == start_a {
                    closed = true;
                    break;
                }
                let mut candidates = Vec::new();
                for next_eid in mesh.vertex_edge_lists.values(cur_b as usize) {
                    if !mesh.is_edge(next_eid)
                        || used_edge[next_eid as usize]
                        || !FDynamicMeshQueries::is_boundary_edge(mesh, next_eid)
                        || !edge_filter(next_eid)
                    {
                        continue;
                    }
                    let (na, nb) = oriented_boundary_edge(mesh, next_eid);
                    if na == cur_b {
                        candidates.push((next_eid, nb));
                    }
                }
                if candidates.is_empty() {
                    loop_verts.push(cur_b);
                    open_span = true;
                    break;
                }
                if candidates.len() > 1 {
                    bowties.push(cur_b);
                }
                let (next_eid, next_b) = candidates[0];
                used_edge[next_eid as usize] = true;
                loop_verts.push(cur_b);
                loop_edges.push(next_eid);
                cur_b = next_b;
            }

            if closed {
                self.loops
                    .push(FEdgeLoop::initialize(loop_verts, loop_edges, Some(bowties)));
            } else if open_span {
                self.saw_open_spans = true;
                self.spans
                    .push(FEdgeSpan::initialize(loop_verts, loop_edges, Some(bowties)));
            }
        }
        true
    }

    /// Return the index of the loop with the most vertices, or `-1` if empty.
    pub fn get_max_vertices_loop_index(&self) -> i32 {
        self.loops
            .iter()
            .enumerate()
            .max_by_key(|(_, l)| l.vertices.len())
            .map_or(-1, |(i, _)| i as i32)
    }

    /// Return the index of the loop with the greatest geometric perimeter, or `-1` if empty.
    pub fn get_longest_loop_index(&self, mesh: &FDynamicMesh3) -> i32 {
        let mut best_idx = -1;
        let mut best_len = 0.0;
        for (i, lp) in self.loops.iter().enumerate() {
            let len = lp.get_perimeter(mesh);
            if len > best_len {
                best_len = len;
                best_idx = i as i32;
            }
        }
        best_idx
    }

    /// Find `(loop_index, local_vertex_index)` for `vertex_id`, or `FIndex2i::invalid()`.
    pub fn find_vertex_in_loop(&self, vertex_id: i32) -> FIndex2i {
        for (li, lp) in self.loops.iter().enumerate() {
            let idx = lp.find_vertex_index(vertex_id);
            if idx >= 0 {
                return FIndex2i::new(li as i32, idx);
            }
        }
        FIndex2i::invalid()
    }

    /// Return the loop index containing `vertex_id`, or `-1`.
    pub fn find_loop_containing_vertex(&self, vertex_id: i32) -> i32 {
        self.loops
            .iter()
            .position(|lp| lp.vertices.contains(&vertex_id))
            .map_or(INVALID_ID, |i| i as i32)
    }

    /// Return the loop index containing `edge_id`, or `-1`.
    pub fn find_loop_containing_edge(&self, edge_id: i32) -> i32 {
        self.loops
            .iter()
            .position(|lp| lp.edges.contains(&edge_id))
            .map_or(INVALID_ID, |i| i as i32)
    }
}
