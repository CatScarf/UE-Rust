use crate::dynamic_mesh3::FDynamicMesh3;
use crate::index_util::INVALID_ID;
use crate::mesh_index_mappings::FMeshIndexMappings;

/// Reversible change record for non-manifold source vertex IDs matching UE 6 FNonManifoldSourceVertexIdAttributeChange.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FNonManifoldSourceVertexIdAttributeChange {
    pub old_source_vertex_ids: Vec<(i32, i32)>,
    pub new_source_vertex_ids: Vec<(i32, i32)>,
    pub old_valid_state: bool,
    pub new_valid_state: bool,
}

impl FNonManifoldSourceVertexIdAttributeChange {
    /// Save the initial source vertex mapping for `vertex_id`.
    pub fn save_initial_vertex(&mut self, attr: &FNonManifoldMappingSupport, vertex_id: i32) {
        if self.old_source_vertex_ids.is_empty() {
            self.old_valid_state = attr.is_non_manifold_vertex_in_source();
        }
        self.old_source_vertex_ids.push((
            vertex_id,
            attr.get_original_non_manifold_vertex_id(vertex_id),
        ));
    }

    /// Store final source vertex mappings for all modified vertices.
    pub fn store_final_vertices(&mut self, attr: &FNonManifoldMappingSupport, vertex_ids: &[i32]) {
        self.new_valid_state = attr.is_non_manifold_vertex_in_source();
        for &vid in vertex_ids {
            self.new_source_vertex_ids
                .push((vid, attr.get_original_non_manifold_vertex_id(vid)));
        }
    }

    /// Apply this change forward (`revert = false`) or backward (`revert = true`).
    pub fn apply(&self, attr: &mut FNonManifoldMappingSupport, revert: bool) -> bool {
        let (pairs, valid_state) = if revert {
            (&self.old_source_vertex_ids, self.old_valid_state)
        } else {
            (&self.new_source_vertex_ids, self.new_valid_state)
        };
        for &(vid, src_id) in pairs {
            attr.set_source_vertex_id(vid, src_id);
        }
        attr.valid = valid_state;
        true
    }
}

/// Non-manifold source-vertex-ID mapping tracker matching UE 6 FNonManifoldMappingSupport.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FNonManifoldMappingSupport {
    pub source_vertex_ids: Vec<i32>,
    pub valid: bool,
}

impl FNonManifoldMappingSupport {
    /// Initialize empty invalid mappings sized to `mesh.max_vertex_id()`.
    pub fn initialize(&mut self, mesh: &FDynamicMesh3) {
        self.source_vertex_ids = vec![INVALID_ID; mesh.max_vertex_id().max(0) as usize];
        self.valid = false;
    }

    /// Attach non-manifold source vertex IDs from `vertex_to_source_map` onto `mesh`.
    pub fn attach_non_manifold_vertex_mapping_data(
        &mut self,
        mesh: &FDynamicMesh3,
        vertex_to_source_map: &[i32],
    ) -> bool {
        let max_v = mesh.max_vertex_id().max(0) as usize;
        if vertex_to_source_map.len() != max_v {
            return false;
        }
        self.source_vertex_ids = vec![INVALID_ID; max_v];
        for vid in 0..mesh.max_vertex_id() {
            if mesh.is_vertex(vid) {
                self.source_vertex_ids[vid as usize] = vertex_to_source_map[vid as usize];
            }
        }
        self.valid = true;
        true
    }

    /// Return true when non-manifold mapping data is attached and has not been invalidated by topology edits.
    pub fn is_non_manifold_vertex_in_source(&self) -> bool {
        self.valid && !self.source_vertex_ids.is_empty()
    }

    /// Return the original non-manifold vertex ID for `vertex_id`, or `vertex_id` when no mapping is active.
    pub fn get_original_non_manifold_vertex_id(&self, vertex_id: i32) -> i32 {
        if !self.valid || vertex_id < 0 {
            return vertex_id;
        }
        self.source_vertex_ids
            .get(vertex_id as usize)
            .copied()
            .unwrap_or(vertex_id)
    }

    /// Set the mapped source vertex ID for `vertex_id`.
    pub fn set_source_vertex_id(&mut self, vertex_id: i32, source_vertex_id: i32) {
        if vertex_id < 0 {
            return;
        }
        let idx = vertex_id as usize;
        if idx >= self.source_vertex_ids.len() {
            self.source_vertex_ids.resize(idx + 1, INVALID_ID);
        }
        self.source_vertex_ids[idx] = source_vertex_id;
    }

    /// Copy source vertex mappings across a `FMeshIndexMappings` vertex map.
    pub fn copy_through_mapping(&mut self, source: &Self, mapping: &FMeshIndexMappings) {
        for (&from_vid, &to_vid) in &mapping.vertex_map.forward {
            self.set_source_vertex_id(to_vid, source.get_original_non_manifold_vertex_id(from_vid));
        }
        self.valid = source.valid;
    }

    /// Mark non-manifold mapping invalid after any topological edit (split, flip, collapse, merge).
    pub fn invalidate_on_topology_edit(&mut self) {
        self.valid = false;
    }

    /// Reset and discard all non-manifold mapping data.
    pub fn remove_non_manifold_vertex_mapping_data(&mut self) {
        self.source_vertex_ids.clear();
        self.valid = false;
    }
}
