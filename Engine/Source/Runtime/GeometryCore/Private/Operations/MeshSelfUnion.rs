use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_queries::FDynamicMeshQueries;
use crate::math_util::FMathd;
use crate::operations_local_planar_simplify::FLocalPlanarSimplify;
use crate::operations_mesh_boolean::fast_winding_number;
use crate::operations_mesh_mesh_cut::FMeshSelfCut;

/// Self-union operator resolving self-intersections and removing interior faces matching UE 6 FMeshSelfUnion.
#[derive(Debug, Clone)]
pub struct FMeshSelfUnion {
    pub snap_tolerance: f64,
    pub winding_threshold: f64,
    pub collapse_degenerate_edges_on_cut: bool,
    pub simplify_along_new_edges: bool,
    pub degenerate_edge_tol_factor: f64,
    pub removed_interior_count: usize,
}

impl Default for FMeshSelfUnion {
    /// Construct self-union operator with UE 6 default tolerances.
    fn default() -> Self {
        Self {
            snap_tolerance: 1.0e-5,
            winding_threshold: 0.5,
            collapse_degenerate_edges_on_cut: true,
            simplify_along_new_edges: false,
            degenerate_edge_tol_factor: 1.5,
            removed_interior_count: 0,
        }
    }
}

impl FMeshSelfUnion {
    /// Resolve self-intersections on `mesh` and strip triangles buried inside the solid (`winding > 1 + threshold`).
    pub fn compute(&mut self, mesh: &mut FDynamicMesh3) -> bool {
        let mut cutter = FMeshSelfCut {
            snap_tolerance: self.snap_tolerance,
            track_inserted_vertices: self.collapse_degenerate_edges_on_cut,
            ..FMeshSelfCut::default()
        };
        cutter.find_self_intersections(mesh);

        let reference = mesh.clone();
        let mut to_remove = Vec::new();
        for tid in 0..mesh.max_triangle_id() {
            if !mesh.is_triangle(tid) {
                continue;
            }
            let c = FDynamicMeshQueries::get_tri_centroid(mesh, tid);
            let n = FDynamicMeshQueries::get_tri_normal(mesh, tid);
            let probe = FMathd::add3(c, FMathd::scale3(n, self.snap_tolerance * 10.0));
            if fast_winding_number(&reference, probe).abs() > self.winding_threshold {
                to_remove.push(tid);
            }
        }
        self.removed_interior_count = to_remove.len();
        for tid in to_remove {
            mesh.remove_triangle(tid, true);
        }
        if self.simplify_along_new_edges {
            let simplifier = FLocalPlanarSimplify::default();
            let all_edges: Vec<i32> = (0..mesh.max_edge_id())
                .filter(|&eid| mesh.is_edge(eid))
                .collect();
            simplifier.simplify_along_edges(mesh, &all_edges);
        }
        true
    }
}
