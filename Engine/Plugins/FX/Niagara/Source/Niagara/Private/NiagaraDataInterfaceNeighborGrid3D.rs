use crate::vector_vm::FVectorVMExternalFunctionContext;

const MAX_NEIGHBOR_GRID_CELLS: u64 = 128 * 128 * 128 * 64;

/// CPU neighbor-grid state shared by the neighbor grid VM functions.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(non_camel_case_types)]
pub struct FNDINeighborGrid3DInstanceData_GT {
    pub num_cells: [i32; 3],
    pub cell_size: f32,
    pub max_neighbors_per_cell: u32,
    pub world_bbox_size: [f32; 3],
    pub b_needs_realloc: bool,
}

impl Default for FNDINeighborGrid3DInstanceData_GT {
    /// Create an empty neighbor grid with no allocated cells.
    fn default() -> Self {
        Self {
            num_cells: [0, 0, 0],
            cell_size: 0.0,
            max_neighbors_per_cell: 0,
            world_bbox_size: [0.0; 3],
            b_needs_realloc: false,
        }
    }
}

impl FNDINeighborGrid3DInstanceData_GT {
    /// Create an empty neighbor grid.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return whether all grid dimensions and neighbor counts are positive.
    pub fn is_valid_layout(&self) -> bool {
        self.num_cells.iter().all(|cell| *cell > 0) && self.max_neighbors_per_cell > 0
    }

    /// Recompute cell size after a layout change and clear the pending flag.
    pub fn update_cell_size(&mut self) {
        if !self.b_needs_realloc || !self.is_valid_layout() {
            return;
        }
        let cells = [
            self.num_cells[0] as f32,
            self.num_cells[1] as f32,
            self.num_cells[2] as f32,
        ];
        if cells.iter().all(|cell| *cell > 0.0) {
            self.cell_size = self.world_bbox_size[0] / cells[0];
        }
        self.b_needs_realloc = false;
    }
}

/// Data interface for a three-dimensional neighbor grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraDataInterfaceNeighborGrid3D {
    pub max_neighbors_per_cell: u32,
}

impl Default for FNiagaraDataInterfaceNeighborGrid3D {
    /// Initialize the interface with the engine default neighbor count.
    fn default() -> Self {
        Self {
            max_neighbors_per_cell: 8,
        }
    }
}

impl FNiagaraDataInterfaceNeighborGrid3D {
    /// Create a neighbor grid with the default neighbor count.
    pub fn new() -> Self {
        Self::default()
    }

    /// Execute the WorldBBoxSize VM function over the instance registers.
    pub fn get_world_bbox_size(
        &self,
        instance_data: &FNDINeighborGrid3DInstanceData_GT,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let out_x = context.get_next_register();
        let out_y = context.get_next_register();
        let out_z = context.get_next_register();
        for instance_index in 0..context.get_num_instances() {
            out_x.set_f32(instance_index, instance_data.world_bbox_size[0]);
            out_y.set_f32(instance_index, instance_data.world_bbox_size[1]);
            out_z.set_f32(instance_index, instance_data.world_bbox_size[2]);
        }
    }

    /// Execute the NumCells VM function over the instance registers.
    pub fn get_num_cells(
        &self,
        instance_data: &FNDINeighborGrid3DInstanceData_GT,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let out_x = context.get_next_register();
        let out_y = context.get_next_register();
        let out_z = context.get_next_register();
        for instance_index in 0..context.get_num_instances() {
            out_x.set_u32(instance_index, instance_data.num_cells[0] as u32);
            out_y.set_u32(instance_index, instance_data.num_cells[1] as u32);
            out_z.set_u32(instance_index, instance_data.num_cells[2] as u32);
        }
    }

    /// Execute the MaxNeighborsPerCell VM function over the instance registers.
    pub fn get_max_neighbors_per_cell(
        &self,
        instance_data: &FNDINeighborGrid3DInstanceData_GT,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let out_value = context.get_next_register();
        for instance_index in 0..context.get_num_instances() {
            out_value.set_u32(instance_index, instance_data.max_neighbors_per_cell);
        }
    }

    /// Execute the SetNumCells VM function over the instance registers.
    pub fn set_num_cells(
        &self,
        instance_data: &mut FNDINeighborGrid3DInstanceData_GT,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let in_x = context.get_next_register();
        let in_y = context.get_next_register();
        let in_z = context.get_next_register();
        let in_max_neighbors = context.get_next_register();
        let out_success = context.get_next_register();
        let num_instances = context.get_num_instances();
        for instance_index in 0..num_instances {
            let new_x = in_x.get_u32(instance_index) as i32;
            let new_y = in_y.get_u32(instance_index) as i32;
            let new_z = in_z.get_u32(instance_index) as i32;
            let new_max = in_max_neighbors.get_u32(instance_index);
            let total_cells = (new_x.max(0) as u64)
                .saturating_mul(new_y.max(0) as u64)
                .saturating_mul(new_z.max(0) as u64)
                .saturating_mul(u64::from(new_max));
            let success = num_instances == 1
                && new_x >= 0
                && new_y >= 0
                && new_z >= 0
                && total_cells > 0
                && total_cells <= MAX_NEIGHBOR_GRID_CELLS;
            out_success.set_u32(instance_index, u32::from(success));
            if success {
                let new_cells = [new_x.max(1), new_y.max(1), new_z.max(1)];
                instance_data.b_needs_realloc = instance_data.num_cells != new_cells
                    || instance_data.max_neighbors_per_cell != new_max;
                instance_data.num_cells = new_cells;
                instance_data.max_neighbors_per_cell = new_max;
            }
        }
    }

    /// Finish a simulation tick by validating pending grid reallocation.
    pub fn per_instance_tick_post_simulate(
        &self,
        instance_data: &mut FNDINeighborGrid3DInstanceData_GT,
    ) -> bool {
        instance_data.update_cell_size();
        false
    }

    /// Return whether two neighbor grid configurations are identical.
    pub fn equals(&self, other: &Self) -> bool {
        self.max_neighbors_per_cell == other.max_neighbors_per_cell
    }
}
