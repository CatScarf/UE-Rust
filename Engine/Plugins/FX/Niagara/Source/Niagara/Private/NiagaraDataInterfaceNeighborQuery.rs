/// Maximum supported grid cell count matching `fx.MaxNiagaraNeighborQueryCells`.
pub const MAX_NIAGARA_NEIGHBOR_QUERY_CELLS: u32 = 512 * 512 * 512;

/// Game-thread configuration state matching `FNDINeighborQueryInstanceData_GT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNDINeighborQueryInstanceDataGT {
    pub num_cells: [i32; 3],
    pub max_cells_per_particle: u32,
    pub b_count_only: bool,
    pub b_use_persistent_ids: bool,
    pub b_needs_realloc: bool,
}

impl Default for FNDINeighborQueryInstanceDataGT {
    fn default() -> Self {
        Self {
            num_cells: [0, 0, 0],
            max_cells_per_particle: 1,
            b_count_only: false,
            b_use_persistent_ids: true,
            b_needs_realloc: false,
        }
    }
}

/// Counting-sort neighbor query instance buffers matching `FNDINeighborQueryInstanceData_RT`.
#[derive(Clone, Debug)]
pub struct FNDINeighborQueryInstanceDataRT {
    pub clear_before_non_iteration_stage: bool,
    pub num_cells: [i32; 3],
    pub max_cells_per_particle: u32,
    pub num_particles: u32,
    pub allocated_num_slots: u32,
    pub allocated_num_cells: u32,
    pub b_count_only: bool,
    pub b_use_persistent_ids: bool,
    pub b_needs_realloc: bool,
    pub cell_id_buffer: Vec<i32>,
    pub particle_id_index_buffer: Vec<i32>,
    pub cell_count_buffer: Vec<i32>,
    pub cell_offset_buffer: Vec<i32>,
    pub particle_list_buffer: Vec<i32>,
    pub acquire_tag_buffer: Vec<i32>,
    pub acquire_tag_list_buffer: Vec<i32>,
    next_slot_write: usize,
}

impl Default for FNDINeighborQueryInstanceDataRT {
    fn default() -> Self {
        Self {
            clear_before_non_iteration_stage: true,
            num_cells: [0, 0, 0],
            max_cells_per_particle: 1,
            num_particles: 0,
            allocated_num_slots: 0,
            allocated_num_cells: 0,
            b_count_only: false,
            b_use_persistent_ids: true,
            b_needs_realloc: false,
            cell_id_buffer: Vec::new(),
            particle_id_index_buffer: Vec::new(),
            cell_count_buffer: Vec::new(),
            cell_offset_buffer: Vec::new(),
            particle_list_buffer: Vec::new(),
            acquire_tag_buffer: Vec::new(),
            acquire_tag_list_buffer: Vec::new(),
            next_slot_write: 0,
        }
    }
}

impl FNDINeighborQueryInstanceDataRT {
    /// Allocate or resize counting-sort slot and cell buffers matching `ResizeBuffers`.
    pub fn resize_buffers(&mut self) -> bool {
        let total_cells_u64 = (self.num_cells[0].max(0) as u64)
            * (self.num_cells[1].max(0) as u64)
            * (self.num_cells[2].max(0) as u64);
        if total_cells_u64 > u64::from(MAX_NIAGARA_NEIGHBOR_QUERY_CELLS) {
            return false;
        }
        let total_cells = total_cells_u64 as u32;
        let num_slots = ((u64::from(self.num_particles) * u64::from(self.max_cells_per_particle))
            .max(1))
        .min(u64::from(u32::MAX)) as u32;

        if num_slots > self.allocated_num_slots {
            self.cell_id_buffer.resize(num_slots as usize, -1);
            if !self.b_count_only {
                self.particle_list_buffer.resize(num_slots as usize, -1);
                if self.b_use_persistent_ids {
                    self.particle_id_index_buffer.resize(num_slots as usize, -1);
                    self.acquire_tag_buffer.resize(num_slots as usize, 0);
                    self.acquire_tag_list_buffer.resize(num_slots as usize, 0);
                }
            }
            self.allocated_num_slots = num_slots;
        }

        if !self.b_use_persistent_ids || self.b_count_only {
            self.particle_id_index_buffer.clear();
            self.acquire_tag_buffer.clear();
            self.acquire_tag_list_buffer.clear();
        }

        if total_cells != self.allocated_num_cells {
            let cell_buf_size = (total_cells as usize) + 1;
            self.cell_count_buffer.resize(cell_buf_size, 0);
            if !self.b_count_only {
                self.cell_offset_buffer.resize(cell_buf_size, 0);
            } else {
                self.cell_offset_buffer.clear();
            }
            self.allocated_num_cells = total_cells;
        }

        self.b_needs_realloc = false;
        true
    }

    /// Clear slot assignments and histogram counts for a new simulation pass.
    pub fn clear_stage(&mut self) {
        self.cell_id_buffer.fill(-1);
        self.cell_count_buffer.fill(0);
        self.cell_offset_buffer.fill(0);
        self.particle_list_buffer.fill(-1);
        self.particle_id_index_buffer.fill(-1);
        self.acquire_tag_buffer.fill(0);
        self.acquire_tag_list_buffer.fill(0);
        self.next_slot_write = 0;
    }

    fn total_cells(&self) -> usize {
        (self.num_cells[0].max(0) as usize)
            * (self.num_cells[1].max(0) as usize)
            * (self.num_cells[2].max(0) as usize)
    }

    fn linear_cell(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        if x < 0
            || y < 0
            || z < 0
            || x >= self.num_cells[0]
            || y >= self.num_cells[1]
            || z >= self.num_cells[2]
        {
            return None;
        }
        let nx = self.num_cells[0] as usize;
        let ny = self.num_cells[1] as usize;
        Some((z as usize) * nx * ny + (y as usize) * nx + (x as usize))
    }

    fn push_slot(&mut self, cell_id: i32, particle_index: i32, acquire_tag: i32) -> bool {
        if self.next_slot_write >= self.cell_id_buffer.len() {
            return false;
        }
        let slot = self.next_slot_write;
        self.next_slot_write += 1;
        self.cell_id_buffer[slot] = cell_id;
        if !self.b_count_only && self.b_use_persistent_ids {
            self.particle_id_index_buffer[slot] = particle_index;
            self.acquire_tag_buffer[slot] = acquire_tag;
        } else if !self.b_count_only {
            if self.particle_id_index_buffer.len() < self.cell_id_buffer.len() {
                self.particle_id_index_buffer
                    .resize(self.cell_id_buffer.len(), -1);
            }
            self.particle_id_index_buffer[slot] = particle_index;
        }
        true
    }

    /// Insert one particle into its floor(index_pos) cell (`AddParticle`).
    pub fn add_particle(
        &mut self,
        b_enabled: bool,
        index_pos: [f32; 3],
        particle_index: i32,
        acquire_tag: i32,
    ) -> bool {
        let out_of_grid = self.total_cells() as i32;
        if !b_enabled {
            return self.push_slot(out_of_grid, particle_index, acquire_tag);
        }
        let cx = index_pos[0].floor() as i32;
        let cy = index_pos[1].floor() as i32;
        let cz = index_pos[2].floor() as i32;
        let cell_id = self
            .linear_cell(cx, cy, cz)
            .map(|c| c as i32)
            .unwrap_or(out_of_grid);
        self.push_slot(cell_id, particle_index, acquire_tag)
    }

    /// Insert one particle into all cells within `radius` cells of `index_pos` (`AddParticleWithRadius`).
    pub fn add_particle_with_radius(
        &mut self,
        b_enabled: bool,
        index_pos: [f32; 3],
        radius: f32,
        particle_index: i32,
        acquire_tag: i32,
    ) -> bool {
        if !b_enabled {
            return false;
        }
        let r = radius.max(0.0);
        let min_x = (index_pos[0] - r).floor() as i32;
        let max_x = (index_pos[0] + r).floor() as i32;
        let min_y = (index_pos[1] - r).floor() as i32;
        let max_y = (index_pos[1] + r).floor() as i32;
        let min_z = (index_pos[2] - r).floor() as i32;
        let max_z = (index_pos[2] + r).floor() as i32;
        let mut written = 0u32;
        for z in min_z..=max_z {
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    if written >= self.max_cells_per_particle {
                        return true;
                    }
                    if let Some(cell) = self.linear_cell(x, y, z) {
                        self.push_slot(cell as i32, particle_index, acquire_tag);
                        written += 1;
                    }
                }
            }
        }
        written > 0
    }

    /// Insert particle into its 2x2x2 positive neighborhood (`AddParticleToOverlappedCells`).
    pub fn add_particle_to_overlapped_cells(
        &mut self,
        b_enabled: bool,
        index_pos: [f32; 3],
        particle_index: i32,
        acquire_tag: i32,
    ) -> bool {
        if !b_enabled {
            return false;
        }
        let bx = index_pos[0].floor() as i32;
        let by = index_pos[1].floor() as i32;
        let bz = index_pos[2].floor() as i32;
        let mut written = 0u32;
        for dz in 0..=1 {
            for dy in 0..=1 {
                for dx in 0..=1 {
                    if written >= self.max_cells_per_particle {
                        return true;
                    }
                    if let Some(cell) = self.linear_cell(bx + dx, by + dy, bz + dz) {
                        self.push_slot(cell as i32, particle_index, acquire_tag);
                        written += 1;
                    }
                }
            }
        }
        written > 0
    }

    /// Insert particle into its 3x3x3 centered neighborhood (`AddParticleToNeighborCells`).
    pub fn add_particle_to_neighbor_cells(
        &mut self,
        b_enabled: bool,
        index_pos: [f32; 3],
        particle_index: i32,
        acquire_tag: i32,
    ) -> bool {
        if !b_enabled {
            return false;
        }
        let bx = index_pos[0].floor() as i32;
        let by = index_pos[1].floor() as i32;
        let bz = index_pos[2].floor() as i32;
        let mut written = 0u32;
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if written >= self.max_cells_per_particle {
                        return true;
                    }
                    if let Some(cell) = self.linear_cell(bx + dx, by + dy, bz + dz) {
                        self.push_slot(cell as i32, particle_index, acquire_tag);
                        written += 1;
                    }
                }
            }
        }
        written > 0
    }

    /// Run histogram, exclusive prefix sum, and scatter passes matching GPU counting sort.
    pub fn build_sorted_lists(&mut self) {
        let cell_buckets = self.total_cells() + 1;
        if self.cell_count_buffer.len() < cell_buckets {
            return;
        }
        self.cell_count_buffer.fill(0);
        for &cid in &self.cell_id_buffer[..self.next_slot_write] {
            if cid >= 0 && (cid as usize) < cell_buckets {
                self.cell_count_buffer[cid as usize] += 1;
            }
        }
        if self.b_count_only {
            return;
        }
        let mut running = 0i32;
        for i in 0..cell_buckets {
            self.cell_offset_buffer[i] = running;
            running += self.cell_count_buffer[i];
        }
        let mut write_cursors = self.cell_offset_buffer.clone();
        for slot in 0..self.next_slot_write {
            let cid = self.cell_id_buffer[slot];
            if cid >= 0 && (cid as usize) < cell_buckets {
                let dst = write_cursors[cid as usize] as usize;
                write_cursors[cid as usize] += 1;
                if dst < self.particle_list_buffer.len() {
                    self.particle_list_buffer[dst] = self
                        .particle_id_index_buffer
                        .get(slot)
                        .copied()
                        .unwrap_or(slot as i32);
                    if self.b_use_persistent_ids && dst < self.acquire_tag_list_buffer.len() {
                        self.acquire_tag_list_buffer[dst] =
                            self.acquire_tag_buffer.get(slot).copied().unwrap_or(0);
                    }
                }
            }
        }
    }

    /// Return number of particles binned in cell `(x, y, z)` (`GetParticleNeighborCount`).
    pub fn get_particle_neighbor_count(&self, x: i32, y: i32, z: i32) -> i32 {
        self.linear_cell(x, y, z)
            .and_then(|c| self.cell_count_buffer.get(c).copied())
            .unwrap_or(0)
    }

    /// Return `(particle_index, acquire_tag)` for `neighbor_idx` in cell `(x, y, z)` (`GetParticleNeighbor`).
    pub fn get_particle_neighbor(&self, x: i32, y: i32, z: i32, neighbor_idx: i32) -> (i32, i32) {
        if self.b_count_only || neighbor_idx < 0 {
            return (-1, 0);
        }
        let Some(cell) = self.linear_cell(x, y, z) else {
            return (-1, 0);
        };
        let count = self.cell_count_buffer.get(cell).copied().unwrap_or(0);
        if neighbor_idx >= count {
            return (-1, 0);
        }
        let offset = self.cell_offset_buffer.get(cell).copied().unwrap_or(0) + neighbor_idx;
        let idx = self
            .particle_list_buffer
            .get(offset as usize)
            .copied()
            .unwrap_or(-1);
        let tag = if self.b_use_persistent_ids {
            self.acquire_tag_list_buffer
                .get(offset as usize)
                .copied()
                .unwrap_or(0)
        } else {
            0
        };
        (idx, tag)
    }

    /// Return `(particle_index, acquire_tag, num_sorted)` at linear `sorted_index` (`GetSortedParticle`).
    pub fn get_sorted_particle(&self, sorted_index: i32) -> (i32, i32, i32) {
        if self.b_count_only {
            return (-1, -1, 0);
        }
        let num_sorted = self.next_slot_write as i32;
        if sorted_index < 0 || sorted_index >= num_sorted {
            return (-1, -1, num_sorted);
        }
        let idx = self
            .particle_list_buffer
            .get(sorted_index as usize)
            .copied()
            .unwrap_or(-1);
        let tag = if self.b_use_persistent_ids {
            self.acquire_tag_list_buffer
                .get(sorted_index as usize)
                .copied()
                .unwrap_or(-1)
        } else {
            -1
        };
        (idx, tag, num_sorted)
    }
}

/// Spatial counting-sort neighbor query data interface matching `UNiagaraDataInterfaceNeighborQuery`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceNeighborQuery {
    pub num_cells: [i32; 3],
    pub world_bbox_size: [f32; 3],
    pub max_cells_per_particle: u32,
    pub b_count_only: bool,
    pub b_use_persistent_ids: bool,
}

impl Default for UNiagaraDataInterfaceNeighborQuery {
    /// Initialize neighbor query grid with 1 cell per particle and persistent IDs enabled.
    fn default() -> Self {
        Self {
            num_cells: [8, 8, 8],
            world_bbox_size: [100.0, 100.0, 100.0],
            max_cells_per_particle: 1,
            b_count_only: false,
            b_use_persistent_ids: true,
        }
    }
}

impl UNiagaraDataInterfaceNeighborQuery {
    /// Update grid cell dimensions and `max_cells_per_particle`, rejecting overflow above `MAX_NIAGARA_NEIGHBOR_QUERY_CELLS`.
    pub fn set_num_cells(
        &mut self,
        nx: i32,
        ny: i32,
        nz: i32,
        max_cells_per_particle: u32,
    ) -> bool {
        if nx <= 0 || ny <= 0 || nz <= 0 || max_cells_per_particle == 0 {
            return false;
        }
        let total = (nx as u64) * (ny as u64) * (nz as u64);
        if total > u64::from(MAX_NIAGARA_NEIGHBOR_QUERY_CELLS) {
            return false;
        }
        self.num_cells = [nx, ny, nz];
        self.max_cells_per_particle = max_cells_per_particle;
        true
    }

    /// Compute cell size in world units (`world_bbox_size / num_cells`).
    pub fn cell_size(&self) -> [f32; 3] {
        [
            self.world_bbox_size[0] / self.num_cells[0].max(1) as f32,
            self.world_bbox_size[1] / self.num_cells[1].max(1) as f32,
            self.world_bbox_size[2] / self.num_cells[2].max(1) as f32,
        ]
    }

    /// Convert `[0, 1]` unit coordinates to cell-corner float indices (`UnitToCellCornerFloatIndex`).
    pub fn unit_to_cell_corner_float_index(&self, unit: [f32; 3]) -> [f32; 3] {
        [
            unit[0] * self.num_cells[0] as f32,
            unit[1] * self.num_cells[1] as f32,
            unit[2] * self.num_cells[2] as f32,
        ]
    }

    /// Instantiate runtime counting-sort buffers sized for `num_particles`.
    pub fn create_instance_data(&self, num_particles: u32) -> FNDINeighborQueryInstanceDataRT {
        let mut rt = FNDINeighborQueryInstanceDataRT {
            num_cells: self.num_cells,
            max_cells_per_particle: self.max_cells_per_particle,
            num_particles,
            b_count_only: self.b_count_only,
            b_use_persistent_ids: self.b_use_persistent_ids,
            b_needs_realloc: true,
            ..FNDINeighborQueryInstanceDataRT::default()
        };
        let _ = rt.resize_buffers();
        rt
    }
}
