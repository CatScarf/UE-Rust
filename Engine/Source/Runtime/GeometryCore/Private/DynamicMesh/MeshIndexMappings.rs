use crate::dynamic_mesh_attribute_set::FDynamicMeshAttributeSet;
use crate::index_util::INVALID_ID;
use std::collections::BTreeMap;

/// Sparse integer-to-integer index mapping matching UE 6 FIndexMapi.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FIndexMapi {
    pub forward: BTreeMap<i32, i32>,
}

impl FIndexMapi {
    /// Insert or overwrite mapping `from_id -> to_id`.
    pub fn add(&mut self, from_id: i32, to_id: i32) {
        self.forward.insert(from_id, to_id);
    }

    /// Look up the mapped target ID for `from_id`, or `INVALID_ID`.
    pub fn get_to(&self, from_id: i32) -> i32 {
        self.forward.get(&from_id).copied().unwrap_or(INVALID_ID)
    }

    /// Return true when `from_id` is mapped.
    pub fn contains_from(&self, from_id: i32) -> bool {
        self.forward.contains_key(&from_id)
    }

    /// Clear all stored mappings.
    pub fn reset(&mut self) {
        self.forward.clear();
    }
}

/// Complete vertex, triangle, group, and overlay index mappings matching UE 6 FMeshIndexMappings.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMeshIndexMappings {
    pub vertex_map: FIndexMapi,
    pub triangle_map: FIndexMapi,
    pub group_map: FIndexMapi,
    pub color_map: FIndexMapi,
    pub uv_maps: Vec<FIndexMapi>,
    pub normal_maps: Vec<FIndexMapi>,
}

impl FMeshIndexMappings {
    /// Resize per-layer UV and normal mapping tables to match `attributes`.
    pub fn initialize(&mut self, attributes: Option<&FDynamicMeshAttributeSet>) {
        if let Some(attrs) = attributes {
            self.uv_maps
                .resize(attrs.uv_layers.len(), FIndexMapi::default());
            self.normal_maps
                .resize(attrs.normal_layers.len(), FIndexMapi::default());
        }
    }

    /// Record a vertex ID correspondence `from_vid -> to_vid`.
    pub fn set_vertex(&mut self, from_vid: i32, to_vid: i32) {
        self.vertex_map.add(from_vid, to_vid);
    }

    /// Record a triangle ID correspondence `from_tid -> to_tid`.
    pub fn set_triangle(&mut self, from_tid: i32, to_tid: i32) {
        self.triangle_map.add(from_tid, to_tid);
    }

    /// Record a triangle group ID correspondence `from_gid -> to_gid`.
    pub fn set_group(&mut self, from_gid: i32, to_gid: i32) {
        self.group_map.add(from_gid, to_gid);
    }

    /// Look up mapped vertex ID or `INVALID_ID`.
    pub fn get_new_vertex(&self, from_vid: i32) -> i32 {
        self.vertex_map.get_to(from_vid)
    }

    /// Look up mapped triangle ID or `INVALID_ID`.
    pub fn get_new_triangle(&self, from_tid: i32) -> i32 {
        self.triangle_map.get_to(from_tid)
    }

    /// Clear all index maps while preserving allocated layer counts.
    pub fn reset(&mut self) {
        self.vertex_map.reset();
        self.triangle_map.reset();
        self.group_map.reset();
        self.color_map.reset();
        for m in &mut self.uv_maps {
            m.reset();
        }
        for m in &mut self.normal_maps {
            m.reset();
        }
    }
}
