use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_queries::FDynamicMeshQueries;
use crate::index_util::INVALID_ID;
use crate::selections_mesh_vertex_selection::FMeshVertexSelection;
use std::collections::BTreeSet;

/// Set-based triangle selection on FDynamicMesh3 matching UE 6 FMeshFaceSelection.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMeshFaceSelection {
    pub selected: BTreeSet<i32>,
}

impl FMeshFaceSelection {
    /// Convert a vertex selection into a face selection requiring at least `min_count` (`1..=3`) selected vertices per triangle.
    pub fn from_vertices(
        mesh: &FDynamicMesh3,
        verts: &FMeshVertexSelection,
        min_count: usize,
    ) -> Self {
        let min_c = min_count.clamp(1, 3);
        let mut sel = Self::default();
        if min_c == 1 {
            for &vid in &verts.selected {
                for tid in FDynamicMeshQueries::get_vtx_triangles(mesh, vid) {
                    sel.selected.insert(tid);
                }
            }
            return sel;
        }
        for tid in 0..mesh.max_triangle_id() {
            if !mesh.is_triangle(tid) {
                continue;
            }
            let tri = mesh.get_triangle(tid);
            let n = usize::from(verts.is_selected(tri.a))
                + usize::from(verts.is_selected(tri.b))
                + usize::from(verts.is_selected(tri.c));
            if n >= min_c {
                sel.selected.insert(tid);
            }
        }
        sel
    }

    /// Return the number of selected triangles.
    pub fn num(&self) -> usize {
        self.selected.len()
    }

    /// Return true when triangle `tid` is selected.
    pub fn is_selected(&self, tid: i32) -> bool {
        self.selected.contains(&tid)
    }

    /// Insert triangle `tid` into the selection.
    pub fn select(&mut self, tid: i32) {
        self.selected.insert(tid);
    }

    /// Remove triangle `tid` from the selection.
    pub fn deselect(&mut self, tid: i32) {
        self.selected.remove(&tid);
    }

    /// Return `(is_selection_boundary, is_mesh_boundary)` for edge `eid`.
    pub fn is_selection_boundary_edge(&self, mesh: &FDynamicMesh3, eid: i32) -> (bool, bool) {
        if !mesh.is_edge(eid) {
            return (false, false);
        }
        let et = mesh.edges[eid as usize].tri;
        if et.b == INVALID_ID {
            let sel = self.is_selected(et.a);
            (sel, sel)
        } else {
            let a = self.is_selected(et.a);
            let b = self.is_selected(et.b);
            (a != b, false)
        }
    }

    /// Expand the selection by one vertex-incident ring, filtering candidates with `filter`.
    pub fn expand_to_one_ring_neighbours<F>(&mut self, mesh: &FDynamicMesh3, mut filter: F)
    where
        F: FnMut(i32) -> bool,
    {
        let mut to_add = BTreeSet::new();
        for &tid in &self.selected {
            if !mesh.is_triangle(tid) {
                continue;
            }
            let te = mesh.get_tri_edges(tid);
            let mut boundary_verts = Vec::new();
            for c in 0..3 {
                let eid = te.get(c);
                let (sel_b, mesh_b) = self.is_selection_boundary_edge(mesh, eid);
                if sel_b != mesh_b {
                    let ev = mesh.edges[eid as usize].vert;
                    if !boundary_verts.contains(&ev.a) {
                        boundary_verts.push(ev.a);
                    }
                    if !boundary_verts.contains(&ev.b) {
                        boundary_verts.push(ev.b);
                    }
                }
            }
            for vid in boundary_verts {
                for nbr_t in FDynamicMeshQueries::get_vtx_triangles(mesh, vid) {
                    if !self.is_selected(nbr_t) && filter(nbr_t) {
                        to_add.insert(nbr_t);
                    }
                }
            }
        }
        self.selected.extend(to_add);
    }

    /// Contract the selection by removing all triangles touching a selection boundary vertex.
    pub fn contract_border_by_one_ring_neighbours(&mut self, mesh: &FDynamicMesh3) {
        let mut to_remove = BTreeSet::new();
        for &tid in &self.selected {
            let te = mesh.get_tri_edges(tid);
            for c in 0..3 {
                let (sel_b, mesh_b) = self.is_selection_boundary_edge(mesh, te.get(c));
                if sel_b && !mesh_b {
                    to_remove.insert(tid);
                    break;
                }
            }
        }
        for tid in to_remove {
            self.selected.remove(&tid);
        }
    }
}
