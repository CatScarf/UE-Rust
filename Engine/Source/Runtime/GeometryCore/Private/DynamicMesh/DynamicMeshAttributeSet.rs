use crate::dynamic_mesh_overlay::{
    FDynamicMeshColorOverlay, FDynamicMeshNormalOverlay, FDynamicMeshUVOverlay,
};
use std::collections::BTreeMap;

/// Scope distinguishing engine-native vs user-created attributes matching UE 6 EDynamicMeshAttachedAttributeScope.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum EDynamicMeshAttachedAttributeScope {
    #[default]
    Native = 0,
    User = 1,
}

/// Complete per-mesh attribute bundle matching UE 6 FDynamicMeshAttributeSet.
#[derive(Debug, Clone)]
pub struct FDynamicMeshAttributeSet {
    pub uv_layers: Vec<FDynamicMeshUVOverlay>,
    pub normal_layers: Vec<FDynamicMeshNormalOverlay>,
    pub color_layer: Option<FDynamicMeshColorOverlay>,
    pub material_ids: Option<Vec<i32>>,
    pub polygroup_layers: Vec<Vec<i32>>,
    pub weight_layers: BTreeMap<String, Vec<f32>>,
}

impl Default for FDynamicMeshAttributeSet {
    /// Construct a default attribute set with 1 UV layer and 1 Normal layer matching UE 6.
    fn default() -> Self {
        Self::new(1, 1)
    }
}

impl FDynamicMeshAttributeSet {
    /// Construct an attribute set with `num_uv_layers` and `num_normal_layers`.
    pub fn new(num_uv_layers: usize, num_normal_layers: usize) -> Self {
        Self {
            uv_layers: vec![FDynamicMeshUVOverlay::default(); num_uv_layers],
            normal_layers: vec![FDynamicMeshNormalOverlay::default(); num_normal_layers],
            color_layer: None,
            material_ids: None,
            polygroup_layers: Vec::new(),
            weight_layers: BTreeMap::new(),
        }
    }

    /// Return the primary normal overlay (layer 0), if present.
    pub fn primary_normals(&self) -> Option<&FDynamicMeshNormalOverlay> {
        self.normal_layers.first()
    }

    /// Mutably borrow the primary normal overlay (layer 0).
    pub fn primary_normals_mut(&mut self) -> Option<&mut FDynamicMeshNormalOverlay> {
        self.normal_layers.first_mut()
    }

    /// Return the primary UV overlay (layer 0), if present.
    pub fn primary_uv(&self) -> Option<&FDynamicMeshUVOverlay> {
        self.uv_layers.first()
    }

    /// Enable the primary RGBA color overlay.
    pub fn enable_primary_colors(&mut self) {
        if self.color_layer.is_none() {
            self.color_layer = Some(FDynamicMeshColorOverlay::default());
        }
    }

    /// Enable per-triangle material IDs sized to `num_triangles`.
    pub fn enable_material_id(&mut self, num_triangles: usize) {
        if self.material_ids.is_none() {
            self.material_ids = Some(vec![0; num_triangles]);
        }
    }

    /// Enable primary tangent and bitangent normal layers (3 total normal layers: N, T, B).
    pub fn enable_tangents(&mut self) {
        if self.normal_layers.len() < 3 {
            self.normal_layers
                .resize_with(3, FDynamicMeshNormalOverlay::default);
        }
    }

    /// Return true when primary normal, tangent, and bitangent layers are all allocated.
    pub fn has_tangent_space(&self) -> bool {
        self.normal_layers.len() >= 3
    }
}
