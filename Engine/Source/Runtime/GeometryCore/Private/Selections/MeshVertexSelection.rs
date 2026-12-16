use crate::dynamic_mesh3::FDynamicMesh3;
use crate::selections_mesh_edge_selection::FMeshEdgeSelection;
use crate::selections_mesh_face_selection::FMeshFaceSelection;
use std::collections::BTreeSet;

/// Set-based vertex selection on FDynamicMesh3 matching UE 6 FMeshVertexSelection.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMeshVertexSelection {
    pub selected: BTreeSet<i32>,
}

impl FMeshVertexSelection {
    /// Construct a vertex selection from all vertices belonging to `faces`.
    pub fn from_faces(mesh: &FDynamicMesh3, faces: &FMeshFaceSelection) -> Self {
        let mut sel = Self::default();
        sel.select_triangles(mesh, &faces.selected);
        sel
    }

    /// Construct a vertex selection from all endpoint vertices of `edges`.
    pub fn from_edges(mesh: &FDynamicMesh3, edges: &FMeshEdgeSelection) -> Self {
        let mut sel = Self::default();
        for &eid in &edges.selected {
            if mesh.is_edge(eid) {
                let ev = mesh.edges[eid as usize].vert;
                sel.selected.insert(ev.a);
                sel.selected.insert(ev.b);
            }
        }
        sel
    }

    /// Return the number of selected vertices.
    pub fn num(&self) -> usize {
        self.selected.len()
    }

    /// Return true when `vid` is selected.
    pub fn is_selected(&self, vid: i32) -> bool {
        self.selected.contains(&vid)
    }

    /// Insert vertex `vid` into the selection.
    pub fn select(&mut self, vid: i32) {
        self.selected.insert(vid);
    }

    /// Remove vertex `vid` from the selection.
    pub fn deselect(&mut self, vid: i32) {
        self.selected.remove(&vid);
    }

    /// Select all vertices incident to the given `triangles`.
    pub fn select_triangles(&mut self, mesh: &FDynamicMesh3, triangles: &BTreeSet<i32>) {
        for &tid in triangles {
            if mesh.is_triangle(tid) {
                let tri = mesh.get_triangle(tid);
                self.selected.insert(tri.a);
                self.selected.insert(tri.b);
                self.selected.insert(tri.c);
            }
        }
    }

    /// Expand the vertex selection by one edge-connected neighborhood ring.
    pub fn expand_to_one_ring_neighbours(&mut self, mesh: &FDynamicMesh3) {
        let mut to_add = Vec::new();
        for &vid in &self.selected {
            if !mesh.is_vertex(vid) {
                continue;
            }
            for eid in mesh.vertex_edge_lists.values(vid as usize) {
                if !mesh.is_edge(eid) {
                    continue;
                }
                let ev = mesh.edges[eid as usize].vert;
                let other = if ev.a == vid { ev.b } else { ev.a };
                if !self.selected.contains(&other) {
                    to_add.push(other);
                }
            }
        }
        for v in to_add {
            self.selected.insert(v);
        }
    }

    /// Expand the vertex selection by `n_rings` consecutive one-ring steps.
    pub fn expand_to_n_rings(&mut self, mesh: &FDynamicMesh3, n_rings: usize) {
        for _ in 0..n_rings {
            self.expand_to_one_ring_neighbours(mesh);
        }
    }
}
