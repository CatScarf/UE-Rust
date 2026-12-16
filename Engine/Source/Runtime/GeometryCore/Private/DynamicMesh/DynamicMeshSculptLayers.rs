use crate::dynamic_mesh3::FDynamicMesh3;

/// Per-vertex offset layer used by FDynamicMeshSculptLayers.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FDynamicMeshSculptLayerAttribute {
    pub values: Vec<[f64; 3]>,
}

impl FDynamicMeshSculptLayerAttribute {
    /// Allocate a zero-initialized sculpt layer sized for `vertex_count` vertices.
    pub fn new(vertex_count: usize) -> Self {
        Self {
            values: vec![[0.0; 3]; vertex_count],
        }
    }

    /// Return the 3D offset stored at vertex `vid`.
    pub fn get_value(&self, vid: i32) -> [f64; 3] {
        if vid < 0 {
            return [0.0; 3];
        }
        self.values.get(vid as usize).copied().unwrap_or([0.0; 3])
    }

    /// Set the 3D offset stored at vertex `vid`, resizing if needed.
    pub fn set_value(&mut self, vid: i32, value: [f64; 3]) {
        if vid < 0 {
            return;
        }
        let idx = vid as usize;
        if idx >= self.values.len() {
            self.values.resize(idx + 1, [0.0; 3]);
        }
        self.values[idx] = value;
    }
}

/// Multi-layer weighted vertex sculpting stack matching UE 6 FDynamicMeshSculptLayers.
#[derive(Debug, Clone, PartialEq)]
pub struct FDynamicMeshSculptLayers {
    pub layers: Vec<FDynamicMeshSculptLayerAttribute>,
    pub layer_weights: Vec<f64>,
    pub active_layer: i32,
}

impl Default for FDynamicMeshSculptLayers {
    /// Construct an empty disabled sculpt layer stack.
    fn default() -> Self {
        Self {
            layers: Vec::new(),
            layer_weights: Vec::new(),
            active_layer: -1,
        }
    }
}

impl FDynamicMeshSculptLayers {
    /// Return true when at least one sculpt layer is allocated.
    pub fn is_enabled(&self) -> bool {
        !self.layers.is_empty()
    }

    /// Return the number of sculpt layers.
    pub fn num_layers(&self) -> usize {
        self.layers.len()
    }

    /// Clamp `active_layer` to a valid layer index or `-1` when empty.
    pub fn validate_active_layer(&mut self) {
        if self.layers.is_empty() {
            self.active_layer = -1;
        } else {
            self.active_layer = self.active_layer.clamp(0, self.layers.len() as i32 - 1);
        }
    }

    /// Enable at least `min_layer_count` layers, initializing layer 0 from `mesh` vertex positions when first enabled.
    pub fn enable(&mut self, mesh: &FDynamicMesh3, min_layer_count: usize) {
        let target = min_layer_count.max(1);
        let was_empty = self.layers.is_empty();
        let max_v = mesh.max_vertex_id().max(0) as usize;
        while self.layers.len() < target {
            self.layers
                .push(FDynamicMeshSculptLayerAttribute::new(max_v));
            self.layer_weights.push(1.0);
        }
        if was_empty {
            self.active_layer = 0;
            for vid in 0..mesh.max_vertex_id() {
                if mesh.is_vertex(vid) {
                    self.layers[0].set_value(vid, mesh.get_vertex(vid));
                }
            }
        }
        self.validate_active_layer();
    }

    /// Discard all sculpt layers and reset active layer to `-1`.
    pub fn discard(&mut self) {
        self.layers.clear();
        self.layer_weights.clear();
        self.active_layer = -1;
    }

    /// Switch the active editing layer after syncing current mesh edits into the previously active layer.
    pub fn set_active_layer(&mut self, mesh: &FDynamicMesh3, layer_index: i32) -> i32 {
        self.update_layers_from_mesh(mesh);
        self.active_layer = layer_index;
        self.validate_active_layer();
        self.active_layer
    }

    /// Remove sculpt layer `layer_index` and rebuild mesh vertices from remaining layers.
    pub fn discard_sculpt_layer(&mut self, mesh: &mut FDynamicMesh3, layer_index: usize) -> bool {
        if layer_index >= self.layers.len() {
            return false;
        }
        self.update_layers_from_mesh(mesh);
        self.layers.remove(layer_index);
        self.layer_weights.remove(layer_index);
        self.update_mesh_from_layers(mesh);
        self.validate_active_layer();
        true
    }

    /// Move layer `init_index` to `target_index` via adjacent swaps matching UE 6 MoveLayer.
    pub fn move_layer(
        &mut self,
        mesh: &mut FDynamicMesh3,
        init_index: usize,
        target_index: usize,
    ) -> bool {
        if init_index >= self.layers.len()
            || target_index >= self.layers.len()
            || init_index == target_index
        {
            return false;
        }
        self.update_layers_from_mesh(mesh);
        let mut cur = init_index;
        while cur != target_index {
            let next = if cur < target_index { cur + 1 } else { cur - 1 };
            self.layers.swap(cur, next);
            self.layer_weights.swap(cur, next);
            cur = next;
        }
        self.update_mesh_from_layers(mesh);
        self.validate_active_layer();
        true
    }

    /// Bake layers `(start_index + 1)..=end_index` into `start_index` matching UE 6 MergeSculptLayers.
    pub fn merge_sculpt_layers(
        &mut self,
        mesh: &mut FDynamicMesh3,
        start_index: usize,
        end_index: usize,
        use_weights: bool,
    ) -> bool {
        if end_index >= self.layers.len() || start_index >= end_index {
            return false;
        }
        let active_weight = if use_weights {
            self.layer_weights[start_index]
        } else {
            1.0
        };
        if active_weight == 0.0 {
            return false;
        }
        let inv_w = 1.0 / active_weight;
        self.update_layers_from_mesh(mesh);
        for vid in 0..mesh.max_vertex_id() {
            if !mesh.is_vertex(vid) {
                continue;
            }
            let mut merged = [0.0; 3];
            for idx in (start_index + 1)..=end_index {
                let off = self.layers[idx].get_value(vid);
                let wt = if use_weights {
                    self.layer_weights[idx]
                } else {
                    1.0
                };
                merged[0] += off[0] * wt;
                merged[1] += off[1] * wt;
                merged[2] += off[2] * wt;
            }
            let base = self.layers[start_index].get_value(vid);
            self.layers[start_index].set_value(
                vid,
                [
                    base[0] + merged[0] * inv_w,
                    base[1] + merged[1] * inv_w,
                    base[2] + merged[2] * inv_w,
                ],
            );
        }
        self.layers.drain((start_index + 1)..=end_index);
        self.layer_weights.drain((start_index + 1)..=end_index);
        if !use_weights {
            self.update_mesh_from_layers(mesh);
        }
        self.validate_active_layer();
        true
    }

    /// Update per-layer blend weights and re-evaluate `mesh` positions.
    pub fn update_layer_weights(&mut self, mesh: &mut FDynamicMesh3, weights: &[f64]) {
        self.update_layers_from_mesh(mesh);
        let n = weights.len().min(self.layer_weights.len());
        self.layer_weights[..n].copy_from_slice(&weights[..n]);
        self.update_mesh_from_layers(mesh);
        self.validate_active_layer();
    }

    /// Absorb the difference between current mesh positions and weighted layer sum into `active_layer`.
    pub fn update_layers_from_mesh(&mut self, mesh: &FDynamicMesh3) -> bool {
        if self.layers.is_empty()
            || self.active_layer < 0
            || self.active_layer as usize >= self.layers.len()
        {
            return false;
        }
        let active = self.active_layer as usize;
        let active_weight = self.layer_weights[active];
        if active_weight == 0.0 {
            return false;
        }
        for vid in 0..mesh.max_vertex_id() {
            if !mesh.is_vertex(vid) {
                continue;
            }
            let mut sum = [0.0; 3];
            for (layer, &w) in self.layers.iter().zip(self.layer_weights.iter()) {
                let off = layer.get_value(vid);
                sum[0] += off[0] * w;
                sum[1] += off[1] * w;
                sum[2] += off[2] * w;
            }
            let pos = mesh.get_vertex(vid);
            let orig = self.layers[active].get_value(vid);
            self.layers[active].set_value(
                vid,
                [
                    orig[0] + (pos[0] - sum[0]) / active_weight,
                    orig[1] + (pos[1] - sum[1]) / active_weight,
                    orig[2] + (pos[2] - sum[2]) / active_weight,
                ],
            );
        }
        true
    }

    /// Overwrite `mesh` vertex positions with the weighted sum across all sculpt layers.
    pub fn update_mesh_from_layers(&self, mesh: &mut FDynamicMesh3) -> bool {
        if self.layers.is_empty() || self.layers.len() != self.layer_weights.len() {
            return false;
        }
        for vid in 0..mesh.max_vertex_id() {
            if !mesh.is_vertex(vid) {
                continue;
            }
            let mut sum = [0.0; 3];
            for (layer, &w) in self.layers.iter().zip(self.layer_weights.iter()) {
                let off = layer.get_value(vid);
                sum[0] += off[0] * w;
                sum[1] += off[1] * w;
                sum[2] += off[2] * w;
            }
            mesh.set_vertex(vid, sum);
        }
        true
    }
}
