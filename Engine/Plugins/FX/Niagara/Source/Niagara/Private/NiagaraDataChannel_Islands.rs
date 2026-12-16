use crate::niagara_data_channel::{ENiagaraResourceAccess, ETickingGroup, UNiagaraDataChannel};
use crate::niagara_data_channel_data::FNiagaraDataChannelData;

/// Spatial placement and sizing policy matching UE `ENiagraDataChannel_IslandMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraDataChannelIslandMode {
    #[default]
    AlignedStatic,
    Dynamic,
}

/// Axis-aligned double-precision bounding box for one Data Channel island.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FIslandBounds {
    pub origin: [f64; 3],
    pub box_extent: [f64; 3],
}

impl FIslandBounds {
    /// Construct bounds centered at `origin` with half-extents `box_extent`.
    pub const fn new(origin: [f64; 3], box_extent: [f64; 3]) -> Self {
        Self { origin, box_extent }
    }

    /// Return true when `point` lies inside or on the boundary of this AABB.
    pub fn contains(&self, point: [f64; 3]) -> bool {
        (point[0] - self.origin[0]).abs() <= self.box_extent[0]
            && (point[1] - self.origin[1]).abs() <= self.box_extent[1]
            && (point[2] - self.origin[2]).abs() <= self.box_extent[2]
    }

    /// Compute the Euclidean distance from `point` to the nearest point on this AABB.
    pub fn distance_to_point(&self, point: [f64; 3]) -> f64 {
        let mut dist_sq = 0.0f64;
        for c in 0..3 {
            let d = ((point[c] - self.origin[c]).abs() - self.box_extent[c]).max(0.0);
            dist_sq += d * d;
        }
        dist_sq.sqrt()
    }

    /// Return true when two AABBs overlap on all three axes.
    pub fn intersects(&self, other: &Self) -> bool {
        (self.origin[0] - other.origin[0]).abs() <= (self.box_extent[0] + other.box_extent[0])
            && (self.origin[1] - other.origin[1]).abs()
                <= (self.box_extent[1] + other.box_extent[1])
            && (self.origin[2] - other.origin[2]).abs()
                <= (self.box_extent[2] + other.box_extent[2])
    }
}

/// Single spatial island owning its own `FNiagaraDataChannelData` (`FNDCIsland`).
pub struct FNDCIsland {
    pub bounds: FIslandBounds,
    pub data: FNiagaraDataChannelData,
    b_active: bool,
    b_touched_this_frame: bool,
}

impl FNDCIsland {
    /// Construct a pooled island initialized from `channel`.
    pub fn new(channel: &UNiagaraDataChannel) -> Self {
        Self {
            bounds: FIslandBounds::default(),
            data: FNiagaraDataChannelData::init(channel, false),
            b_active: false,
            b_touched_this_frame: false,
        }
    }

    /// Activate this island at `location` using the channel's sizing policy.
    pub fn on_acquired(
        &mut self,
        location: [f64; 3],
        mode: ENiagaraDataChannelIslandMode,
        initial_extents: [f64; 3],
        max_extents: [f64; 3],
    ) {
        self.bounds = match mode {
            ENiagaraDataChannelIslandMode::AlignedStatic => {
                let mut cell_origin = [0.0f64; 3];
                for c in 0..3 {
                    let cell_size = (max_extents[c] * 2.0).max(1.0);
                    let cell_idx = (location[c] / cell_size).floor();
                    cell_origin[c] = (cell_idx + 0.5) * cell_size;
                }
                FIslandBounds::new(cell_origin, max_extents)
            }
            ENiagaraDataChannelIslandMode::Dynamic => FIslandBounds::new(location, initial_extents),
        };
        self.data.reset();
        self.b_active = true;
        self.b_touched_this_frame = true;
    }

    /// Release this island back to the inactive pool.
    pub fn on_released(&mut self) {
        self.data.reset();
        self.b_active = false;
        self.b_touched_this_frame = false;
    }

    /// Attempt to expand this island's AABB to contain `point` padded by `per_element_extents`.
    pub fn try_grow(
        &mut self,
        point: [f64; 3],
        per_element_extents: [f64; 3],
        max_island_extents: [f64; 3],
    ) -> bool {
        let mut new_min = [0.0f64; 3];
        let mut new_max = [0.0f64; 3];
        for c in 0..3 {
            let cur_min = self.bounds.origin[c] - self.bounds.box_extent[c];
            let cur_max = self.bounds.origin[c] + self.bounds.box_extent[c];
            let pt_min = point[c] - per_element_extents[c];
            let pt_max = point[c] + per_element_extents[c];
            new_min[c] = cur_min.min(pt_min);
            new_max[c] = cur_max.max(pt_max);
            if 0.5 * (new_max[c] - new_min[c]) > max_island_extents[c] {
                return false;
            }
        }
        let origin = [
            0.5 * (new_min[0] + new_max[0]),
            0.5 * (new_min[1] + new_max[1]),
            0.5 * (new_min[2] + new_max[2]),
        ];
        let extent = [
            0.5 * (new_max[0] - new_min[0]),
            0.5 * (new_max[1] - new_min[1]),
            0.5 * (new_max[2] - new_min[2]),
        ];
        self.bounds = FIslandBounds::new(origin, extent);
        self.b_touched_this_frame = true;
        true
    }

    /// Return true when this island holds live data or was written during the current frame.
    pub fn is_being_used(&self) -> bool {
        self.b_active && (self.b_touched_this_frame || self.data.has_data())
    }
}

/// Configuration for a spatially subdivided islands data channel (`UNiagaraDataChannel_Islands`).
#[derive(Clone, Debug)]
pub struct UNiagaraDataChannelIslands {
    pub channel: UNiagaraDataChannel,
    pub mode: ENiagaraDataChannelIslandMode,
    pub initial_extents: [f64; 3],
    pub max_extents: [f64; 3],
    pub per_element_extents: [f64; 3],
    pub island_pool_size: usize,
}

impl UNiagaraDataChannelIslands {
    /// Construct an islands data channel configuration with UE default extents and pool size.
    pub fn new(channel: UNiagaraDataChannel) -> Self {
        Self {
            channel,
            mode: ENiagaraDataChannelIslandMode::AlignedStatic,
            initial_extents: [1000.0, 1000.0, 1000.0],
            max_extents: [5000.0, 5000.0, 5000.0],
            per_element_extents: [250.0, 250.0, 250.0],
            island_pool_size: 4,
        }
    }
}

/// Handler managing pooled spatial islands (`UNiagaraDataChannelHandler_Islands`).
pub struct UNiagaraDataChannelHandlerIslands {
    pub config: UNiagaraDataChannelIslands,
    active_islands: Vec<usize>,
    free_islands: Vec<usize>,
    island_pool: Vec<FNDCIsland>,
}

impl UNiagaraDataChannelHandlerIslands {
    /// Create and pre-warm the island pool for `config`.
    pub fn init(config: UNiagaraDataChannelIslands) -> Self {
        let pool_size = config.island_pool_size;
        let mut island_pool = Vec::with_capacity(pool_size);
        let mut free_islands = Vec::with_capacity(pool_size);
        for i in 0..pool_size {
            island_pool.push(FNDCIsland::new(&config.channel));
            free_islands.push(i);
        }
        Self {
            config,
            active_islands: Vec::new(),
            free_islands,
            island_pool,
        }
    }

    /// Begin a new frame on every active island.
    pub fn begin_frame(&mut self) {
        for &idx in &self.active_islands {
            if let Some(island) = self.island_pool.get_mut(idx) {
                island.b_touched_this_frame = false;
                island.data.begin_frame(&self.config.channel);
            }
        }
    }

    /// Consume publish requests across all active islands for `tick_group`.
    pub fn tick(&mut self, tick_group: ETickingGroup) {
        for &idx in &self.active_islands {
            if let Some(island) = self.island_pool.get_mut(idx) {
                let _ = island
                    .data
                    .consume_publish_requests(&self.config.channel, tick_group);
            }
        }
    }

    /// Finish the frame on active islands and recycle idle islands back into `free_islands`.
    pub fn end_frame(&mut self) {
        let mut i = 0;
        while i < self.active_islands.len() {
            let idx = self.active_islands[i];
            let keep = if let Some(island) = self.island_pool.get_mut(idx) {
                let _ = island.data.end_frame(&self.config.channel);
                island.is_being_used()
            } else {
                false
            };
            if keep {
                i += 1;
            } else {
                self.active_islands.swap_remove(i);
                if let Some(island) = self.island_pool.get_mut(idx) {
                    island.on_released();
                }
                self.free_islands.push(idx);
            }
        }
    }

    /// Find an island covering `location` or grow/allocate one for write access.
    pub fn find_or_create_island(
        &mut self,
        location: [f64; 3],
        access: ENiagaraResourceAccess,
    ) -> Option<usize> {
        // First look for an active island already containing the point.
        for &idx in &self.active_islands {
            if self.island_pool[idx].bounds.contains(location) {
                self.island_pool[idx].b_touched_this_frame = true;
                return Some(idx);
            }
        }

        if access == ENiagaraResourceAccess::ReadOnly {
            return None;
        }

        // In Dynamic mode, attempt to grow the nearest active island before spawning a new one.
        if self.config.mode == ENiagaraDataChannelIslandMode::Dynamic {
            let nearest = self.active_islands.iter().copied().min_by(|&a, &b| {
                let da = self.island_pool[a].bounds.distance_to_point(location);
                let db = self.island_pool[b].bounds.distance_to_point(location);
                da.total_cmp(&db)
            });
            if let Some(idx) = nearest
                && self.island_pool[idx].try_grow(
                    location,
                    self.config.per_element_extents,
                    self.config.max_extents,
                )
            {
                return Some(idx);
            }
        }

        Some(self.activate_new_island(location))
    }

    /// Acquire a free island from the pool (or grow the pool) and activate it at `location`.
    fn activate_new_island(&mut self, location: [f64; 3]) -> usize {
        let idx = if let Some(free_idx) = self.free_islands.pop() {
            free_idx
        } else {
            let new_idx = self.island_pool.len();
            self.island_pool.push(FNDCIsland::new(&self.config.channel));
            new_idx
        };
        self.island_pool[idx].on_acquired(
            location,
            self.config.mode,
            self.config.initial_extents,
            self.config.max_extents,
        );
        self.active_islands.push(idx);
        idx
    }

    /// Return immutable access to an island by pool index.
    pub fn get_island(&self, idx: usize) -> Option<&FNDCIsland> {
        self.island_pool.get(idx)
    }

    /// Return mutable access to an island by pool index.
    pub fn get_island_mut(&mut self, idx: usize) -> Option<&mut FNDCIsland> {
        self.island_pool.get_mut(idx)
    }

    /// Return `(active_count, free_count)` for pool inspection.
    pub fn island_counts(&self) -> (usize, usize) {
        (self.active_islands.len(), self.free_islands.len())
    }
}
