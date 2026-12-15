use crate::compiled_data::FNiagaraVariableBase;

/// Game-thread state for one grid 2D collection instance.
#[derive(Clone, Debug, Default)]
#[allow(non_camel_case_types)]
pub struct FGrid2DCollectionRWInstanceData_GameThread {
    pub clear_before_non_iteration_stage: bool,
    pub num_cells: [i32; 2],
    pub num_attributes: i32,
    pub cell_size: [f32; 2],
    pub world_bbox_size: [f32; 2],
    pub vars: Vec<FNiagaraVariableBase>,
    pub offsets: Vec<u32>,
    pub needs_realloc: bool,
}

impl FGrid2DCollectionRWInstanceData_GameThread {
    /// Create an empty game-thread grid state.
    pub fn new() -> Self {
        Self {
            clear_before_non_iteration_stage: true,
            ..Self::default()
        }
    }

    /// Find an attribute offset matching the requested channel count.
    pub fn find_attribute_index_by_name(&self, name: &str, num_channels: i32) -> i32 {
        for (index, variable) in self.vars.iter().enumerate() {
            if variable.name != name {
                continue;
            }
            let channels = channel_count(&variable.type_name);
            let matches = match num_channels {
                1 => channels == 1,
                2 => channels == 2,
                3 => channels == 3,
                4 => channels == 4,
                _ => false,
            };
            if matches {
                return self.offsets.get(index).copied().unwrap_or(0) as i32;
            }
        }
        -1
    }

    /// Return the current world bounding box size.
    pub fn get_world_bbox_size(&self) -> [f32; 2] {
        self.world_bbox_size
    }

    /// Return the current cell size.
    pub fn get_cell_size(&self) -> [f32; 2] {
        self.cell_size
    }

    /// Return the current grid resolution.
    pub fn get_num_cells(&self) -> [i32; 2] {
        self.num_cells
    }

    /// Recompute the cell size after a resolution change.
    pub fn recompute_cell_size(&mut self) {
        if self.num_cells[0] > 0 && self.num_cells[1] > 0 {
            self.cell_size = [
                self.world_bbox_size[0] / self.num_cells[0] as f32,
                self.world_bbox_size[1] / self.num_cells[1] as f32,
            ];
        }
    }
}

/// Map a serialized type name to its float channel count.
fn channel_count(type_name: &str) -> i32 {
    match type_name {
        "Float" | "float" => 1,
        "Vector2D" | "Vector2f" | "Vec2" | "vec2" => 2,
        "Vector" | "Vector3f" | "Vec3" | "vec3" => 3,
        "Vector4" | "Vector4f" | "Vec4" | "vec4" | "LinearColor" | "Color" => 4,
        _ => 0,
    }
}

/// CPU-side configuration for the two-dimensional grid collection.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataInterfaceGrid2DCollection {
    pub clear_before_non_iteration_stage: bool,
    pub num_cells_x: i32,
    pub num_cells_y: i32,
    pub num_cells_max_axis: i32,
    pub num_attributes: i32,
    pub set_grid_from_max_axis: bool,
    pub world_bbox_size: [f32; 2],
}

impl FNiagaraDataInterfaceGrid2DCollection {
    /// Create a grid collection with the default cleared buffer behavior.
    pub fn new() -> Self {
        Self {
            clear_before_non_iteration_stage: true,
            ..Self::default()
        }
    }

    /// Initialize per-instance grid state and apply resolution scaling.
    pub fn init_per_instance_data(
        &self,
        resolution_multiplier: f32,
    ) -> FGrid2DCollectionRWInstanceData_GameThread {
        let mut instance = FGrid2DCollectionRWInstanceData_GameThread::new();
        instance.clear_before_non_iteration_stage = self.clear_before_non_iteration_stage;
        instance.num_cells = [self.num_cells_x, self.num_cells_y];
        instance.num_attributes = self.num_attributes.max(1);
        instance.world_bbox_size = self.world_bbox_size;
        if !nearly_equal(resolution_multiplier, 1.0) {
            instance.num_cells[0] =
                ((instance.num_cells[0] as f32) * resolution_multiplier).max(1.0) as i32;
            instance.num_cells[1] =
                ((instance.num_cells[1] as f32) * resolution_multiplier).max(1.0) as i32;
        }
        if self.set_grid_from_max_axis {
            let cell_size = self.world_bbox_size[0].max(self.world_bbox_size[1])
                / self.num_cells_max_axis.max(1) as f32;
            instance.num_cells = [
                (self.world_bbox_size[0] / cell_size).floor() as i32,
                (self.world_bbox_size[1] / cell_size).floor() as i32,
            ];
            if self.world_bbox_size[0] > self.world_bbox_size[1]
                && !nearly_equal(
                    cell_size * instance.num_cells[1] as f32,
                    self.world_bbox_size[1],
                )
            {
                instance.num_cells[1] += 1;
            } else if self.world_bbox_size[0] < self.world_bbox_size[1]
                && !nearly_equal(
                    cell_size * instance.num_cells[0] as f32,
                    self.world_bbox_size[0],
                )
            {
                instance.num_cells[0] += 1;
            }
            instance.world_bbox_size = [
                instance.num_cells[0] as f32 * cell_size,
                instance.num_cells[1] as f32 * cell_size,
            ];
        }
        instance.recompute_cell_size();
        instance
    }

    /// Set instance grid resolution using the VM SetNumCells semantics.
    pub fn set_num_cells(
        &self,
        instance: &mut Option<FGrid2DCollectionRWInstanceData_GameThread>,
        new_num_cells_x: i32,
        new_num_cells_y: i32,
        execute: bool,
        resolution_multiplier: f32,
    ) -> bool {
        let valid = instance.is_some() && self.num_cells_x >= 0 && self.num_cells_y >= 0 && execute;
        if valid && let Some(data) = instance.as_mut() {
            let old_num_cells = data.num_cells;
            data.num_cells = [new_num_cells_x, new_num_cells_y];
            if !nearly_equal(resolution_multiplier, 1.0) {
                data.num_cells[0] =
                    ((data.num_cells[0] as f32) * resolution_multiplier).max(1.0) as i32;
                data.num_cells[1] =
                    ((data.num_cells[1] as f32) * resolution_multiplier).max(1.0) as i32;
            }
            data.needs_realloc = old_num_cells != data.num_cells;
        }
        valid
    }

    /// Return the texture size exposed to callers.
    pub fn get_texture_size(
        &self,
        instance: &FGrid2DCollectionRWInstanceData_GameThread,
    ) -> [i32; 2] {
        instance.num_cells
    }

    /// Return the grid world bounding box size.
    pub fn get_world_bbox_size(
        &self,
        instance: &FGrid2DCollectionRWInstanceData_GameThread,
    ) -> [f32; 2] {
        instance.world_bbox_size
    }

    /// Return the grid cell size.
    pub fn get_cell_size(&self, instance: &FGrid2DCollectionRWInstanceData_GameThread) -> [f32; 2] {
        instance.cell_size
    }

    /// Finish a simulation tick and refresh cell size after reallocation.
    pub fn per_instance_tick_post_simulate(
        &self,
        instance: &mut FGrid2DCollectionRWInstanceData_GameThread,
    ) {
        if instance.needs_realloc && instance.num_cells[0] > 0 && instance.num_cells[1] > 0 {
            instance.needs_realloc = false;
            instance.recompute_cell_size();
        }
    }
}

/// Compare two floats using the engine grid tolerance.
fn nearly_equal(left: f32, right: f32) -> bool {
    (left - right).abs() <= 1.0e-4
}
