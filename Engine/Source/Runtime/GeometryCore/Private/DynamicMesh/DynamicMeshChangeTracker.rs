use crate::dynamic_mesh_overlay::TDynamicMeshOverlay;
use crate::dynamic_mesh3::FDynamicMesh3;
use crate::index_util::{FIndex3i, INVALID_ID};
use std::collections::BTreeSet;

/// Snapshot of a single overlay element for undo/redo matching UE 6 TDynamicMeshAttributeChange::FChangeElement.
#[derive(Debug, Clone, PartialEq)]
pub struct FChangeElement<const N: usize> {
    pub element_id: i32,
    pub parent_vertex_id: i32,
    pub value: [f32; N],
}

/// Snapshot of a single overlay triangle assignment matching UE 6 TDynamicMeshAttributeChange::FChangeTriangle.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FChangeOverlayTriangle {
    pub triangle_id: i32,
    pub elements: FIndex3i,
    pub parent_vertices: FIndex3i,
}

/// Reversible change record for a split-element overlay matching UE 6 TDynamicMeshAttributeChange.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct TDynamicMeshAttributeChange<const N: usize> {
    pub old_elements: Vec<FChangeElement<N>>,
    pub old_triangles: Vec<FChangeOverlayTriangle>,
    pub new_elements: Vec<FChangeElement<N>>,
    pub new_triangles: Vec<FChangeOverlayTriangle>,
}

impl<const N: usize> TDynamicMeshAttributeChange<N> {
    /// Save the initial state of overlay element `element_id`.
    pub fn save_initial_element(&mut self, overlay: &TDynamicMeshOverlay<N>, element_id: i32) {
        if let Some(value) = overlay.get_element(element_id) {
            self.old_elements.push(FChangeElement {
                element_id,
                parent_vertex_id: overlay
                    .parent_vertices
                    .get(element_id as usize)
                    .copied()
                    .unwrap_or(INVALID_ID),
                value,
            });
        }
    }

    /// Save the initial overlay triangle binding for `triangle_id`.
    pub fn save_initial_triangle(
        &mut self,
        overlay: &TDynamicMeshOverlay<N>,
        triangle_id: i32,
        parent_vertices: FIndex3i,
    ) {
        self.old_triangles.push(FChangeOverlayTriangle {
            triangle_id,
            elements: overlay.get_triangle(triangle_id),
            parent_vertices,
        });
    }

    /// Record the final state of overlay element `element_id`.
    pub fn store_final_element(&mut self, overlay: &TDynamicMeshOverlay<N>, element_id: i32) {
        if let Some(value) = overlay.get_element(element_id) {
            self.new_elements.push(FChangeElement {
                element_id,
                parent_vertex_id: overlay
                    .parent_vertices
                    .get(element_id as usize)
                    .copied()
                    .unwrap_or(INVALID_ID),
                value,
            });
        }
    }

    /// Record the final overlay triangle binding for `triangle_id`.
    pub fn store_final_triangle(
        &mut self,
        overlay: &TDynamicMeshOverlay<N>,
        triangle_id: i32,
        parent_vertices: FIndex3i,
    ) {
        self.new_triangles.push(FChangeOverlayTriangle {
            triangle_id,
            elements: overlay.get_triangle(triangle_id),
            parent_vertices,
        });
    }

    /// Apply this change forward (`revert = false`) or backward (`revert = true`) onto `overlay`.
    pub fn apply(&self, overlay: &mut TDynamicMeshOverlay<N>, revert: bool) -> bool {
        let (insert_elems, insert_tris) = if revert {
            (&self.old_elements, &self.old_triangles)
        } else {
            (&self.new_elements, &self.new_triangles)
        };
        for elem in insert_elems {
            if elem.element_id < 0 {
                continue;
            }
            let idx = elem.element_id as usize;
            if idx >= overlay.elements.len() {
                overlay.elements.resize(idx + 1, [0.0; N]);
                overlay.element_valid.resize(idx + 1, false);
                overlay.parent_vertices.resize(idx + 1, INVALID_ID);
            }
            overlay.elements[idx] = elem.value;
            overlay.element_valid[idx] = true;
            overlay.parent_vertices[idx] = elem.parent_vertex_id;
        }
        for tri in insert_tris {
            overlay.set_triangle(tri.triangle_id, tri.elements, tri.parent_vertices);
        }
        true
    }
}

/// Snapshot of a mesh vertex for undo/redo matching UE 6 FDynamicMeshChange::FChangeVertex.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FChangeVertex {
    pub vertex_id: i32,
    pub position: [f64; 3],
    pub normal: Option<[f32; 3]>,
    pub color: Option<[f32; 3]>,
    pub uv: Option<[f32; 2]>,
}

/// Snapshot of a mesh triangle for undo/redo matching UE 6 FDynamicMeshChange::FChangeTriangle.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FChangeTriangle {
    pub triangle_id: i32,
    pub vertices: FIndex3i,
    pub group_id: i32,
}

/// Reversible topological and geometric change record matching UE 6 FDynamicMeshChange.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FDynamicMeshChange {
    pub old_vertices: Vec<FChangeVertex>,
    pub old_triangles: Vec<FChangeTriangle>,
    pub new_vertices: Vec<FChangeVertex>,
    pub new_triangles: Vec<FChangeTriangle>,
}

impl FDynamicMeshChange {
    /// Capture a vertex snapshot from `mesh`.
    fn capture_vertex(mesh: &FDynamicMesh3, vertex_id: i32) -> FChangeVertex {
        let idx = vertex_id as usize;
        FChangeVertex {
            vertex_id,
            position: mesh.get_vertex(vertex_id),
            normal: mesh
                .vertex_normals
                .as_ref()
                .and_then(|v| v.get(idx).copied()),
            color: mesh
                .vertex_colors
                .as_ref()
                .and_then(|v| v.get(idx).copied()),
            uv: mesh.vertex_uvs.as_ref().and_then(|v| v.get(idx).copied()),
        }
    }

    /// Capture a triangle snapshot from `mesh`.
    fn capture_triangle(mesh: &FDynamicMesh3, triangle_id: i32) -> FChangeTriangle {
        FChangeTriangle {
            triangle_id,
            vertices: mesh.get_triangle(triangle_id),
            group_id: mesh
                .triangle_groups
                .as_ref()
                .and_then(|g| g.get(triangle_id as usize).copied())
                .unwrap_or(0),
        }
    }

    /// Save the initial state of vertex `vertex_id`.
    pub fn save_initial_vertex(&mut self, mesh: &FDynamicMesh3, vertex_id: i32) {
        if mesh.is_vertex(vertex_id) {
            self.old_vertices
                .push(Self::capture_vertex(mesh, vertex_id));
        }
    }

    /// Save the initial state of triangle `triangle_id`.
    pub fn save_initial_triangle(&mut self, mesh: &FDynamicMesh3, triangle_id: i32) {
        if mesh.is_triangle(triangle_id) {
            self.old_triangles
                .push(Self::capture_triangle(mesh, triangle_id));
        }
    }

    /// Store the final state of vertex `vertex_id`.
    pub fn store_final_vertex(&mut self, mesh: &FDynamicMesh3, vertex_id: i32) {
        if mesh.is_vertex(vertex_id) {
            self.new_vertices
                .push(Self::capture_vertex(mesh, vertex_id));
        }
    }

    /// Store the final state of triangle `triangle_id`.
    pub fn store_final_triangle(&mut self, mesh: &FDynamicMesh3, triangle_id: i32) {
        if mesh.is_triangle(triangle_id) {
            self.new_triangles
                .push(Self::capture_triangle(mesh, triangle_id));
        }
    }

    /// Apply this mesh change forward (`revert = false`) or backward (`revert = true`).
    pub fn apply(&self, mesh: &mut FDynamicMesh3, revert: bool) -> bool {
        let (remove_tris, insert_verts, insert_tris) = if revert {
            (&self.new_triangles, &self.old_vertices, &self.old_triangles)
        } else {
            (&self.old_triangles, &self.new_vertices, &self.new_triangles)
        };
        for tri in remove_tris {
            mesh.remove_triangle(tri.triangle_id, false);
        }
        for v in insert_verts {
            if v.vertex_id < 0 {
                continue;
            }
            let idx = v.vertex_id as usize;
            while mesh.vertices.len() <= idx {
                let vid = mesh.append_vertex([0.0; 3]);
                mesh.vertex_valid[vid as usize] = false;
                mesh.vertex_count -= 1;
            }
            if !mesh.vertex_valid[idx] {
                mesh.vertex_valid[idx] = true;
                mesh.vertex_count += 1;
            }
            mesh.set_vertex(v.vertex_id, v.position);
            if let (Some(n), Some(normals)) = (v.normal, &mut mesh.vertex_normals)
                && idx < normals.len()
            {
                normals[idx] = n;
            }
            if let (Some(c), Some(colors)) = (v.color, &mut mesh.vertex_colors)
                && idx < colors.len()
            {
                colors[idx] = c;
            }
            if let (Some(uv), Some(uvs)) = (v.uv, &mut mesh.vertex_uvs)
                && idx < uvs.len()
            {
                uvs[idx] = uv;
            }
        }
        for tri in insert_tris {
            mesh.append_triangle(tri.vertices, tri.group_id);
        }
        true
    }
}

/// Incremental change tracker recording modified vertices and triangles matching UE 6 FDynamicMeshChangeTracker.
#[derive(Debug, Default, Clone)]
pub struct FDynamicMeshChangeTracker {
    pub change: FDynamicMeshChange,
    pub saved_vertices: BTreeSet<i32>,
    pub saved_triangles: BTreeSet<i32>,
    pub max_triangle_id_before: i32,
    pub max_vertex_id_before: i32,
}

impl FDynamicMeshChangeTracker {
    /// Start tracking edits on `mesh`.
    pub fn begin_change(&mut self, mesh: &FDynamicMesh3) {
        self.change = FDynamicMeshChange::default();
        self.saved_vertices.clear();
        self.saved_triangles.clear();
        self.max_vertex_id_before = mesh.max_vertex_id();
        self.max_triangle_id_before = mesh.max_triangle_id();
    }

    /// Save vertex `vid` if it has not been saved yet during this transaction.
    pub fn save_vertex(&mut self, mesh: &FDynamicMesh3, vid: i32) {
        if self.saved_vertices.insert(vid) {
            self.change.save_initial_vertex(mesh, vid);
        }
    }

    /// Save triangle `tid` and its three corner vertices before editing.
    pub fn save_triangle(&mut self, mesh: &FDynamicMesh3, tid: i32, save_vertices: bool) {
        if !mesh.is_triangle(tid) {
            return;
        }
        if save_vertices {
            let tri = mesh.get_triangle(tid);
            self.save_vertex(mesh, tri.a);
            self.save_vertex(mesh, tri.b);
            self.save_vertex(mesh, tri.c);
        }
        if self.saved_triangles.insert(tid) {
            self.change.save_initial_triangle(mesh, tid);
        }
    }

    /// Finish tracking and return the completed reversible FDynamicMeshChange.
    pub fn end_change(&mut self, mesh: &FDynamicMesh3) -> FDynamicMeshChange {
        for &vid in &self.saved_vertices {
            self.change.store_final_vertex(mesh, vid);
        }
        for vid in self.max_vertex_id_before..mesh.max_vertex_id() {
            if mesh.is_vertex(vid) {
                self.change.store_final_vertex(mesh, vid);
            }
        }
        for &tid in &self.saved_triangles {
            self.change.store_final_triangle(mesh, tid);
        }
        for tid in self.max_triangle_id_before..mesh.max_triangle_id() {
            if mesh.is_triangle(tid) {
                self.change.store_final_triangle(mesh, tid);
            }
        }
        std::mem::take(&mut self.change)
    }
}
