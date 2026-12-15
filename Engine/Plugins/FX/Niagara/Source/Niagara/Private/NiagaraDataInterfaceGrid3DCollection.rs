use crate::compiled_data::FNiagaraVariableBase;

/// Grid resolution initialization method.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ESetResolutionMethod {
    #[default]
    Independent,
    MaxAxis,
    CellSize,
}

/// Game-thread state for one grid 3D collection instance.
#[derive(Clone, Debug, Default)]
#[allow(non_camel_case_types)]
pub struct FGrid3DCollectionRWInstanceData_GameThread {
    pub clear_before_non_iteration_stage: bool,
    pub num_cells: [i32; 3],
    pub num_tiles: [i32; 3],
    pub total_num_attributes: i32,
    pub total_num_named_attributes: i32,
    pub cell_size: [f32; 3],
    pub world_bbox_size: [f32; 3],
    pub use_rgba_texture: bool,
    pub vars: Vec<FNiagaraVariableBase>,
    pub offsets: Vec<u32>,
    pub needs_realloc: bool,
}

impl FGrid3DCollectionRWInstanceData_GameThread {
    /// Create an empty game-thread grid state.
    pub fn new() -> Self {
        Self {
            clear_before_non_iteration_stage: true,
            use_rgba_texture: false,
            ..Self::default()
        }
    }

    /// Find an attribute offset matching the requested channel count.
    pub fn find_attribute_index_by_name(&self, name: &str, num_channels: i32) -> i32 {
        for (index, variable) in self.vars.iter().enumerate() {
            if variable.name != name {
                continue;
            }
            if channel_count(&variable.type_name) == num_channels {
                return self.offsets.get(index).copied().unwrap_or(0) as i32;
            }
        }
        -1
    }

    /// Return the current world bounding box size.
    pub fn get_world_bbox_size(&self) -> [f32; 3] {
        self.world_bbox_size
    }

    /// Return the current cell size.
    pub fn get_cell_size(&self) -> [f32; 3] {
        self.cell_size
    }

    /// Return the current grid resolution.
    pub fn get_num_cells(&self) -> [i32; 3] {
        self.num_cells
    }

    /// Convert a unit position to a float grid index with half-cell centering.
    pub fn unit_to_float_index(&self, unit: [f32; 3]) -> [f32; 3] {
        [
            unit[0] * self.num_cells[0] as f32 - 0.5,
            unit[1] * self.num_cells[1] as f32 - 0.5,
            unit[2] * self.num_cells[2] as f32 - 0.5,
        ]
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

/// CPU-side configuration for the three-dimensional grid collection.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataInterfaceGrid3DCollection {
    pub clear_before_non_iteration_stage: bool,
    pub num_cells: [i32; 3],
    pub cell_size: f32,
    pub num_cells_max_axis: i32,
    pub set_resolution_method: ESetResolutionMethod,
    pub num_attributes: i32,
    pub world_bbox_size: [f32; 3],
}

impl FNiagaraDataInterfaceGrid3DCollection {
    /// Create a grid collection with the default cleared buffer behavior.
    pub fn new() -> Self {
        Self {
            clear_before_non_iteration_stage: true,
            ..Self::default()
        }
    }

    /// Initialize per-instance grid state using the configured resolution method.
    pub fn init_per_instance_data(
        &self,
        resolution_multiplier: f32,
    ) -> FGrid3DCollectionRWInstanceData_GameThread {
        let mut instance = FGrid3DCollectionRWInstanceData_GameThread::new();
        instance.clear_before_non_iteration_stage = self.clear_before_non_iteration_stage;
        instance.total_num_attributes = self.num_attributes;
        instance.total_num_named_attributes = 0;
        match self.set_resolution_method {
            ESetResolutionMethod::Independent => {
                instance.num_cells = self.num_cells;
                instance.world_bbox_size = self.world_bbox_size;
                instance.cell_size = [
                    self.world_bbox_size[0] / instance.num_cells[0].max(1) as f32,
                    self.world_bbox_size[1] / instance.num_cells[1].max(1) as f32,
                    self.world_bbox_size[2] / instance.num_cells[2].max(1) as f32,
                ];
            }
            ESetResolutionMethod::MaxAxis => {
                let max_extent = self.world_bbox_size[0]
                    .max(self.world_bbox_size[1])
                    .max(self.world_bbox_size[2]);
                let cell = max_extent / self.num_cells_max_axis.max(1) as f32;
                instance.cell_size = [cell; 3];
            }
            ESetResolutionMethod::CellSize => {
                instance.cell_size = [self.cell_size; 3];
            }
        }
        if self.set_resolution_method != ESetResolutionMethod::Independent {
            instance.num_cells = [
                (self.world_bbox_size[0] / instance.cell_size[0].max(f32::EPSILON)).floor() as i32,
                (self.world_bbox_size[1] / instance.cell_size[0].max(f32::EPSILON)).floor() as i32,
                (self.world_bbox_size[2] / instance.cell_size[0].max(f32::EPSILON)).floor() as i32,
            ];
            let cell = instance.cell_size[0];
            if self.world_bbox_size[0] > self.world_bbox_size[1]
                && self.world_bbox_size[0] > self.world_bbox_size[2]
            {
                if !nearly_equal(cell * instance.num_cells[1] as f32, self.world_bbox_size[1]) {
                    instance.num_cells[1] += 1;
                }
                if !nearly_equal(cell * instance.num_cells[2] as f32, self.world_bbox_size[2]) {
                    instance.num_cells[2] += 1;
                }
            } else if self.world_bbox_size[1] > self.world_bbox_size[0]
                && self.world_bbox_size[1] > self.world_bbox_size[2]
            {
                if !nearly_equal(cell * instance.num_cells[0] as f32, self.world_bbox_size[0]) {
                    instance.num_cells[0] += 1;
                }
                if !nearly_equal(cell * instance.num_cells[2] as f32, self.world_bbox_size[2]) {
                    instance.num_cells[2] += 1;
                }
            } else if self.world_bbox_size[2] > self.world_bbox_size[0]
                && self.world_bbox_size[2] > self.world_bbox_size[1]
            {
                if !nearly_equal(cell * instance.num_cells[0] as f32, self.world_bbox_size[0]) {
                    instance.num_cells[0] += 1;
                }
                if !nearly_equal(cell * instance.num_cells[1] as f32, self.world_bbox_size[1]) {
                    instance.num_cells[1] += 1;
                }
            }
            instance.world_bbox_size = [
                instance.num_cells[0] as f32 * cell,
                instance.num_cells[1] as f32 * cell,
                instance.num_cells[2] as f32 * cell,
            ];
        }
        if instance.num_cells[0] <= 0 || instance.num_cells[1] <= 0 || instance.num_cells[2] <= 0 {
            instance.num_cells = [
                instance.num_cells[0].max(1),
                instance.num_cells[1].max(1),
                instance.num_cells[2].max(1),
            ];
        }
        if !nearly_equal(resolution_multiplier, 1.0) {
            instance.num_cells = [
                ((instance.num_cells[0] as f32) * resolution_multiplier).max(1.0) as i32,
                ((instance.num_cells[1] as f32) * resolution_multiplier).max(1.0) as i32,
                ((instance.num_cells[2] as f32) * resolution_multiplier).max(1.0) as i32,
            ];
        }
        instance
    }

    /// Set instance grid resolution using the VM SetNumCells semantics.
    pub fn set_num_cells(
        &self,
        instance: &mut Option<FGrid3DCollectionRWInstanceData_GameThread>,
        new_num_cells: [i32; 3],
        execute: bool,
        resolution_multiplier: f32,
    ) -> bool {
        let valid = instance.is_some()
            && self.num_cells[0] >= 0
            && self.num_cells[1] >= 0
            && self.num_cells[2] >= 0
            && execute;
        if valid && let Some(data) = instance.as_mut() {
            let old_num_cells = data.num_cells;
            data.num_cells = new_num_cells;
            if !nearly_equal(resolution_multiplier, 1.0) {
                data.num_cells = [
                    ((data.num_cells[0] as f32) * resolution_multiplier).max(1.0) as i32,
                    ((data.num_cells[1] as f32) * resolution_multiplier).max(1.0) as i32,
                    ((data.num_cells[2] as f32) * resolution_multiplier).max(1.0) as i32,
                ];
            }
            data.needs_realloc = old_num_cells != data.num_cells;
        }
        valid
    }

    /// Return the grid world bounding box size.
    pub fn get_world_bbox_size(
        &self,
        instance: &FGrid3DCollectionRWInstanceData_GameThread,
    ) -> [f32; 3] {
        instance.world_bbox_size
    }

    /// Return the grid cell size.
    pub fn get_cell_size(&self, instance: &FGrid3DCollectionRWInstanceData_GameThread) -> [f32; 3] {
        instance.cell_size
    }

    /// Finish a simulation tick and refresh cell size after reallocation.
    pub fn per_instance_tick_post_simulate(
        &self,
        instance: &mut FGrid3DCollectionRWInstanceData_GameThread,
    ) {
        if instance.needs_realloc
            && instance.num_cells[0] > 0
            && instance.num_cells[1] > 0
            && instance.num_cells[2] > 0
        {
            instance.needs_realloc = false;
            instance.cell_size = [
                instance.world_bbox_size[0] / instance.num_cells[0] as f32,
                instance.world_bbox_size[1] / instance.num_cells[1] as f32,
                instance.world_bbox_size[2] / instance.num_cells[2] as f32,
            ];
        }
    }
}

/// Compare two floats using the engine grid tolerance.
fn nearly_equal(left: f32, right: f32) -> bool {
    (left - right).abs() <= 1.0e-4
}
