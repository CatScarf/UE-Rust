/// Sentinel invalid index value matching UE `INDEX_NONE` cast to `uint32`.
pub const INDEX_NONE_U32: u32 = u32::MAX;

/// Number of indirect dispatch entries batched per `FNiagaraDispatchIndirectArgsGenCS` pass.
pub const DISPATCH_INDIRECT_BATCH_SIZE: usize = 64;

/// Global HLSL variable suffix constants matching UE `UNiagaraDataInterfaceRWBase`.
pub const NUM_ATTRIBUTES_NAME: &str = "_NumAttributes";
pub const NUM_NAMED_ATTRIBUTES_NAME: &str = "_NumNamedAttributes";
pub const NUM_CELLS_NAME: &str = "_NumCells";
pub const UNIT_TO_UV_NAME: &str = "_UnitToUV";
pub const CELL_SIZE_NAME: &str = "_CellSize";
pub const WORLD_BBOX_SIZE_NAME: &str = "_WorldBBoxSize";

/// Canonical VM/HLSL function names shared by Grid2D and Grid3D interfaces.
pub const FN_NUM_CELLS: &str = "GetNumCells";
pub const FN_CELL_SIZE: &str = "GetCellSize";
pub const FN_WORLD_BBOX_SIZE: &str = "GetWorldBBoxSize";
pub const FN_SIMULATION_TO_UNIT: &str = "SimulationToUnit";
pub const FN_UNIT_TO_SIMULATION: &str = "UnitToSimulation";
pub const FN_UNIT_TO_INDEX: &str = "UnitToIndex";
pub const FN_UNIT_TO_FLOAT_INDEX: &str = "UnitToFloatIndex";
pub const FN_INDEX_TO_UNIT: &str = "IndexToUnit";
pub const FN_INDEX_TO_UNIT_STAGGERED_X: &str = "IndexToUnitStaggeredX";
pub const FN_INDEX_TO_UNIT_STAGGERED_Y: &str = "IndexToUnitStaggeredY";
pub const FN_INDEX_TO_LINEAR: &str = "IndexToLinear";
pub const FN_LINEAR_TO_INDEX: &str = "LinearToIndex";
pub const FN_EXECUTION_INDEX_TO_GRID_INDEX: &str = "ExecutionIndexToGridIndex";
pub const FN_EXECUTION_INDEX_TO_UNIT: &str = "ExecutionIndexToUnit";

/// Grid resolution calculation strategy matching UE `ESetResolutionMethod`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ESetResolutionMethod {
    #[default]
    Independent,
    MaxAxis,
    CellSize,
}

/// Dispatch arguments produced for one GPU simulation stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraSimStageDispatchArgs {
    pub element_count: [i32; 3],
    pub gpu_element_count_offset: u32,
    pub indirect_buffer_id: Option<u32>,
    pub indirect_byte_offset: u32,
}

impl Default for FNiagaraSimStageDispatchArgs {
    /// Construct empty direct dispatch arguments.
    fn default() -> Self {
        Self {
            element_count: [0, 0, 0],
            gpu_element_count_offset: INDEX_NONE_U32,
            indirect_buffer_id: None,
            indirect_byte_offset: 0,
        }
    }
}

/// Single queued indirect dispatch argument generation task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraDispatchIndirectInfo {
    pub counter_offsets: [u32; 3],
    pub thread_group_size: [u32; 3],
    pub indirect_entry_index: u32,
}

/// Context collecting direct or indirect dispatch args for RW data interfaces.
#[derive(Clone, Debug, Default)]
pub struct FNDIGpuComputeDispatchArgsGenContext {
    pub system_instance_id: u64,
    pub thread_group_size: [u32; 3],
    pub dispatch_args: FNiagaraSimStageDispatchArgs,
    next_indirect_buffer_id: u32,
    active_indirect_buffer_id: Option<u32>,
    pending_indirect_infos: Vec<FNiagaraDispatchIndirectInfo>,
    flushed_pass_count: u32,
}

impl FNDIGpuComputeDispatchArgsGenContext {
    /// Create a dispatch-argument generator context with the given compute group size.
    pub fn new(system_instance_id: u64, thread_group_size: [u32; 3]) -> Self {
        Self {
            system_instance_id,
            thread_group_size,
            dispatch_args: FNiagaraSimStageDispatchArgs::default(),
            next_indirect_buffer_id: 1,
            active_indirect_buffer_id: None,
            pending_indirect_infos: Vec::new(),
            flushed_pass_count: 0,
        }
    }

    /// Configure a 1D direct dispatch with an optional GPU instance counter offset.
    pub fn set_direct_1d(&mut self, element_count: i32, gpu_count_offset: u32) {
        self.set_direct([element_count, 1, 1], gpu_count_offset);
    }

    /// Configure a 2D direct dispatch with an optional GPU instance counter offset.
    pub fn set_direct_2d(&mut self, element_count_xy: [i32; 2], gpu_count_offset: u32) {
        self.set_direct(
            [element_count_xy[0], element_count_xy[1], 1],
            gpu_count_offset,
        );
    }

    /// Configure a 3D direct dispatch with an optional GPU instance counter offset.
    pub fn set_direct(&mut self, element_count: [i32; 3], gpu_count_offset: u32) {
        self.dispatch_args.element_count = element_count;
        self.dispatch_args.gpu_element_count_offset = gpu_count_offset;
    }

    /// Configure an explicit indirect dispatch buffer and byte offset.
    pub fn set_indirect(&mut self, buffer_id: u32, byte_offset: u32) {
        self.dispatch_args.indirect_buffer_id = Some(buffer_id);
        self.dispatch_args.indirect_byte_offset = byte_offset;
    }

    /// Allocate an indirect dispatch entry driven by up to three GPU counter offsets.
    pub fn create_indirect(&mut self, counter_offsets: [u32; 3]) -> (u32, u32) {
        let buffer_id = match self.active_indirect_buffer_id {
            Some(id) => id,
            None => {
                let id = self.next_indirect_buffer_id;
                self.next_indirect_buffer_id = self.next_indirect_buffer_id.saturating_add(1);
                self.active_indirect_buffer_id = Some(id);
                id
            }
        };
        let entry_idx = self.pending_indirect_infos.len() as u32;
        self.dispatch_args.indirect_buffer_id = Some(buffer_id);
        self.dispatch_args.indirect_byte_offset = entry_idx * 16;
        self.pending_indirect_infos
            .push(FNiagaraDispatchIndirectInfo {
                counter_offsets,
                thread_group_size: self.thread_group_size,
                indirect_entry_index: entry_idx,
            });
        if self.pending_indirect_infos.len() >= DISPATCH_INDIRECT_BATCH_SIZE {
            self.flush_pass();
        }
        (buffer_id, entry_idx)
    }

    /// Flush all queued indirect dispatch generation items into a compute pass.
    pub fn flush_pass(&mut self) -> Vec<FNiagaraDispatchIndirectInfo> {
        if self.pending_indirect_infos.is_empty() {
            return Vec::new();
        }
        self.flushed_pass_count += 1;
        self.active_indirect_buffer_id = None;
        std::mem::take(&mut self.pending_indirect_infos)
    }

    /// Return the total number of flushed indirect-argument generation passes.
    pub fn flushed_pass_count(&self) -> u32 {
        self.flushed_pass_count
    }
}

/// Base 3D RW grid data interface matching UE `UNiagaraDataInterfaceGrid3D`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceGrid3D {
    pub clear_before_non_iteration_stage: bool,
    pub num_cells: [i32; 3],
    pub cell_size: f32,
    pub num_cells_max_axis: i32,
    pub set_resolution_method: ESetResolutionMethod,
    pub world_bbox_size: [f32; 3],
}

impl Default for UNiagaraDataInterfaceGrid3D {
    /// Construct a Grid3D matching UE constructor defaults.
    fn default() -> Self {
        Self {
            clear_before_non_iteration_stage: true,
            num_cells: [3, 3, 3],
            cell_size: 1.0,
            num_cells_max_axis: 10,
            set_resolution_method: ESetResolutionMethod::Independent,
            world_bbox_size: [100.0, 100.0, 100.0],
        }
    }
}

impl UNiagaraDataInterfaceGrid3D {
    /// Compute effective 3D cell resolution according to `set_resolution_method`.
    pub fn resolve_num_cells(&self) -> [i32; 3] {
        match self.set_resolution_method {
            ESetResolutionMethod::Independent => [
                self.num_cells[0].max(1),
                self.num_cells[1].max(1),
                self.num_cells[2].max(1),
            ],
            ESetResolutionMethod::MaxAxis => {
                let max_extent = self.world_bbox_size[0]
                    .max(self.world_bbox_size[1])
                    .max(self.world_bbox_size[2])
                    .max(1e-6);
                let max_cells = self.num_cells_max_axis.max(1) as f32;
                [
                    ((self.world_bbox_size[0] / max_extent) * max_cells)
                        .round()
                        .max(1.0) as i32,
                    ((self.world_bbox_size[1] / max_extent) * max_cells)
                        .round()
                        .max(1.0) as i32,
                    ((self.world_bbox_size[2] / max_extent) * max_cells)
                        .round()
                        .max(1.0) as i32,
                ]
            }
            ESetResolutionMethod::CellSize => {
                let cs = self.cell_size.max(1e-6);
                [
                    (self.world_bbox_size[0] / cs).round().max(1.0) as i32,
                    (self.world_bbox_size[1] / cs).round().max(1.0) as i32,
                    (self.world_bbox_size[2] / cs).round().max(1.0) as i32,
                ]
            }
        }
    }

    /// Return the per-axis world cell size vector.
    pub fn cell_size_vec(&self) -> [f32; 3] {
        let cells = self.resolve_num_cells();
        [
            self.world_bbox_size[0] / cells[0] as f32,
            self.world_bbox_size[1] / cells[1] as f32,
            self.world_bbox_size[2] / cells[2] as f32,
        ]
    }

    /// Return the inverse cell resolution (`UnitToUV`).
    pub fn unit_to_uv(&self) -> [f32; 3] {
        let cells = self.resolve_num_cells();
        [
            1.0 / cells[0] as f32,
            1.0 / cells[1] as f32,
            1.0 / cells[2] as f32,
        ]
    }

    /// Transform a 3D simulation point into unit grid space using a row-major 4x4 matrix.
    pub fn simulation_to_unit(sim: [f32; 3], sim_to_unit: &[[f32; 4]; 4]) -> [f32; 3] {
        mul_point_row_major(sim, sim_to_unit)
    }

    /// Transform a unit-space coordinate back to simulation space using a row-major 4x4 matrix.
    pub fn unit_to_simulation(unit: [f32; 3], unit_to_sim: &[[f32; 4]; 4]) -> [f32; 3] {
        mul_point_row_major(unit, unit_to_sim)
    }

    /// Convert unit coordinates to continuous cell-centered float indices.
    pub fn unit_to_float_index(&self, unit: [f32; 3]) -> [f32; 3] {
        let cells = self.resolve_num_cells();
        [
            unit[0] * cells[0] as f32 - 0.5,
            unit[1] * cells[1] as f32 - 0.5,
            unit[2] * cells[2] as f32 - 0.5,
        ]
    }

    /// Convert unit coordinates to rounded integer cell indices.
    pub fn unit_to_index(&self, unit: [f32; 3]) -> [i32; 3] {
        let f = self.unit_to_float_index(unit);
        [
            f[0].round() as i32,
            f[1].round() as i32,
            f[2].round() as i32,
        ]
    }

    /// Convert cell indices to normalized cell-center unit coordinates.
    pub fn index_to_unit(&self, index: [f32; 3]) -> [f32; 3] {
        let uv = self.unit_to_uv();
        [
            (index[0] + 0.5) * uv[0],
            (index[1] + 0.5) * uv[1],
            (index[2] + 0.5) * uv[2],
        ]
    }

    /// Flatten 3D cell coordinates into a linear buffer index.
    pub fn index_to_linear(&self, index: [i32; 3]) -> i32 {
        let cells = self.resolve_num_cells();
        index[0] + index[1] * cells[0] + index[2] * cells[0] * cells[1]
    }

    /// Unpack a linear cell index into 3D `(x, y, z)` coordinates.
    pub fn linear_to_index(&self, linear: i32) -> [i32; 3] {
        let cells = self.resolve_num_cells();
        let x = linear % cells[0];
        let y = (linear / cells[0]) % cells[1];
        let z = linear / (cells[0] * cells[1]);
        [x, y, z]
    }

    /// Convert a linear execution index to a unit-space coordinate.
    pub fn execution_index_to_unit(&self, linear: i32) -> [f32; 3] {
        let idx = self.linear_to_index(linear);
        self.index_to_unit([idx[0] as f32, idx[1] as f32, idx[2] as f32])
    }
}

/// Base 2D RW grid data interface matching UE `UNiagaraDataInterfaceGrid2D`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceGrid2D {
    pub clear_before_non_iteration_stage: bool,
    pub num_cells_x: i32,
    pub num_cells_y: i32,
    pub num_cells_max_axis: i32,
    pub num_attributes: i32,
    pub set_grid_from_max_axis: bool,
    pub world_bbox_size: [f32; 2],
}

impl Default for UNiagaraDataInterfaceGrid2D {
    /// Construct a Grid2D matching UE constructor defaults.
    fn default() -> Self {
        Self {
            clear_before_non_iteration_stage: true,
            num_cells_x: 3,
            num_cells_y: 3,
            num_cells_max_axis: 3,
            num_attributes: 0,
            set_grid_from_max_axis: false,
            world_bbox_size: [100.0, 100.0],
        }
    }
}

impl UNiagaraDataInterfaceGrid2D {
    /// Compute effective 2D cell resolution honoring `set_grid_from_max_axis`.
    pub fn resolve_num_cells(&self) -> [i32; 2] {
        if !self.set_grid_from_max_axis {
            return [self.num_cells_x.max(1), self.num_cells_y.max(1)];
        }
        let max_extent = self.world_bbox_size[0]
            .max(self.world_bbox_size[1])
            .max(1e-6);
        let max_cells = self.num_cells_max_axis.max(1) as f32;
        [
            ((self.world_bbox_size[0] / max_extent) * max_cells)
                .round()
                .max(1.0) as i32,
            ((self.world_bbox_size[1] / max_extent) * max_cells)
                .round()
                .max(1.0) as i32,
        ]
    }

    /// Return the inverse 2D cell resolution (`UnitToUV`).
    pub fn unit_to_uv(&self) -> [f32; 2] {
        let cells = self.resolve_num_cells();
        [1.0 / cells[0] as f32, 1.0 / cells[1] as f32]
    }

    /// Convert 2D unit coordinates to continuous cell-centered float indices.
    pub fn unit_to_float_index(&self, unit: [f32; 2]) -> [f32; 2] {
        let cells = self.resolve_num_cells();
        [
            unit[0] * cells[0] as f32 - 0.5,
            unit[1] * cells[1] as f32 - 0.5,
        ]
    }

    /// Convert 2D unit coordinates to rounded integer cell indices.
    pub fn unit_to_index(&self, unit: [f32; 2]) -> [i32; 2] {
        let f = self.unit_to_float_index(unit);
        [f[0].round() as i32, f[1].round() as i32]
    }

    /// Convert 2D cell indices to cell-centered unit coordinates `(u, v, 0)`.
    pub fn index_to_unit(&self, index: [f32; 2]) -> [f32; 3] {
        let uv = self.unit_to_uv();
        [(index[0] + 0.5) * uv[0], (index[1] + 0.5) * uv[1], 0.0]
    }

    /// Convert 2D cell indices to X-face staggered MAC unit coordinates.
    pub fn index_to_unit_staggered_x(&self, index: [f32; 2]) -> [f32; 3] {
        let uv = self.unit_to_uv();
        [index[0] * uv[0], (index[1] + 0.5) * uv[1], 0.0]
    }

    /// Convert 2D cell indices to Y-face staggered MAC unit coordinates.
    pub fn index_to_unit_staggered_y(&self, index: [f32; 2]) -> [f32; 3] {
        let uv = self.unit_to_uv();
        [(index[0] + 0.5) * uv[0], index[1] * uv[1], 0.0]
    }

    /// Flatten 2D cell indices into a linear index.
    pub fn index_to_linear(&self, index: [i32; 2]) -> i32 {
        let cells = self.resolve_num_cells();
        index[0] + index[1] * cells[0]
    }

    /// Unpack a linear index into 2D `(x, y)` cell indices.
    pub fn linear_to_index(&self, linear: i32) -> [i32; 2] {
        let cells = self.resolve_num_cells();
        [linear % cells[0], linear / cells[0]]
    }
}

/// Multiply a 3D point `(x, y, z, 1)` by a row-major 4x4 HLSL matrix (`mul(float4(p, 1), M)`).
fn mul_point_row_major(p: [f32; 3], m: &[[f32; 4]; 4]) -> [f32; 3] {
    [
        p[0] * m[0][0] + p[1] * m[1][0] + p[2] * m[2][0] + m[3][0],
        p[0] * m[0][1] + p[1] * m[1][1] + p[2] * m[2][1] + m[3][1],
        p[0] * m[0][2] + p[1] * m[1][2] + p[2] * m[2][2] + m[3][2],
    ]
}
