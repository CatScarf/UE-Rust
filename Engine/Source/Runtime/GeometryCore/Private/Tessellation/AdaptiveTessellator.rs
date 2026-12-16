use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_edits::FDynamicMeshEdits;
use crate::math_util::FMathd;
use std::sync::atomic::{AtomicBool, Ordering};

/// Runtime toggle matching UE 6 CVar `r.Geometry.AdaptiveTessellation.ParallelSort`.
static ADAPTIVE_TESSELLATION_PARALLEL_SORT: AtomicBool = AtomicBool::new(true);

/// Return whether adaptive tessellation position-hash sorting uses parallel sort.
pub fn adaptive_tessellation_parallel_sort() -> bool {
    ADAPTIVE_TESSELLATION_PARALLEL_SORT.load(Ordering::Relaxed)
}

/// Set whether adaptive tessellation position-hash sorting uses parallel sort.
pub fn set_adaptive_tessellation_parallel_sort(enabled: bool) {
    ADAPTIVE_TESSELLATION_PARALLEL_SORT.store(enabled, Ordering::Relaxed);
}

/// Adaptive edge-length / displacement-error triangle tessellator matching UE 6 TAdaptiveTessellator.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FAdaptiveTessellator {
    pub max_edge_length: f64,
    pub max_subdivision_passes: usize,
}

impl Default for FAdaptiveTessellator {
    /// Construct an adaptive tessellator with `max_edge_length = 1.0` and up to `4` passes.
    fn default() -> Self {
        Self {
            max_edge_length: 1.0,
            max_subdivision_passes: 4,
        }
    }
}

impl FAdaptiveTessellator {
    /// Subdivide all edges in `mesh` exceeding `max_edge_length` over at most `max_subdivision_passes` iterations.
    pub fn tessellate(&self, mesh: &mut FDynamicMesh3) -> usize {
        let max_len_sq = self.max_edge_length * self.max_edge_length;
        let mut total_splits = 0usize;
        for _ in 0..self.max_subdivision_passes {
            let mut long_edges = Vec::new();
            for eid in 0..mesh.max_edge_id() {
                if !mesh.is_edge(eid) {
                    continue;
                }
                let e = mesh.edges[eid as usize];
                let d = FMathd::sub3(mesh.get_vertex(e.vert.a), mesh.get_vertex(e.vert.b));
                if FMathd::dot3(d, d) > max_len_sq {
                    long_edges.push(eid);
                }
            }
            if long_edges.is_empty() {
                break;
            }
            for eid in long_edges {
                if mesh.is_edge(eid) && FDynamicMeshEdits::split_edge(mesh, eid, 0.5).is_some() {
                    total_splits += 1;
                }
            }
        }
        total_splits
    }
}
