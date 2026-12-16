use crate::dynamic_mesh3::FDynamicMesh3;
use crate::selections_mesh_face_selection::FMeshFaceSelection;
use crate::selections_mesh_vertex_selection::FMeshVertexSelection;
use std::collections::BTreeSet;

/// Set-based edge selection on FDynamicMesh3 matching UE 6 FMeshEdgeSelection.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMeshEdgeSelection {
    pub selected: BTreeSet<i32>,
}

impl FMeshEdgeSelection {
    /// Convert a vertex selection to an edge selection requiring at least `min_count` selected endpoints.
    pub fn from_vertices(
        mesh: &FDynamicMesh3,
        verts: &FMeshVertexSelection,
        min_count: usize,
    ) -> Self {
        let mut sel = Self::default();
        for eid in 0..mesh.max_edge_id() {
            if !mesh.is_edge(eid) {
                continue;
            }
            let ev = mesh.edges[eid as usize].vert;
            let n = usize::from(verts.is_selected(ev.a)) + usize::from(verts.is_selected(ev.b));
            if n >= min_count {
                sel.selected.insert(eid);
            }
        }
        sel
    }

    /// Convert a face selection to an edge selection requiring at least `min_count` (`1..=2`) incident faces.
    pub fn from_faces(mesh: &FDynamicMesh3, faces: &FMeshFaceSelection, min_count: usize) -> Self {
        let min_c = min_count.clamp(1, 2);
        let mut sel = Self::default();
        if min_c == 1 {
            for &tid in &faces.selected {
                if mesh.is_triangle(tid) {
                    let te = mesh.get_tri_edges(tid);
                    sel.selected.insert(te.a);
                    sel.selected.insert(te.b);
                    sel.selected.insert(te.c);
                }
            }
        } else {
            for eid in 0..mesh.max_edge_id() {
                if !mesh.is_edge(eid) {
                    continue;
                }
                let et = mesh.edges[eid as usize].tri;
                if faces.is_selected(et.a) && faces.is_selected(et.b) {
                    sel.selected.insert(eid);
                }
            }
        }
        sel
    }

    /// Select all boundary edges of the triangle region `faces` matching UE 6 SelectBoundaryTriEdges.
    pub fn select_boundary_tri_edges(&mut self, mesh: &FDynamicMesh3, faces: &FMeshFaceSelection) {
        for &tid in &faces.selected {
            if !mesh.is_triangle(tid) {
                continue;
            }
            let te = mesh.get_tri_edges(tid);
            for c in 0..3 {
                let eid = te.get(c);
                if !mesh.is_edge(eid) {
                    continue;
                }
                let et = mesh.edges[eid as usize].tri;
                let other = if et.a == tid { et.b } else { et.a };
                if !faces.is_selected(other) {
                    self.selected.insert(eid);
                }
            }
        }
    }

    /// Return the number of selected edges.
    pub fn num(&self) -> usize {
        self.selected.len()
    }

    /// Return true when `eid` is selected.
    pub fn is_selected(&self, eid: i32) -> bool {
        self.selected.contains(&eid)
    }
}
