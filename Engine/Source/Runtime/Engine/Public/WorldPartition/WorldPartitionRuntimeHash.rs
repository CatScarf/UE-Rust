/// Streaming state of a WorldPartition runtime cell matching UE 6 enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EWorldPartitionRuntimeCellState {
    #[default]
    Unloaded,
    Loaded,
    Activated,
}

/// Target state requested by a streaming source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EStreamingSourceTargetState {
    Loaded,
    #[default]
    Activated,
}

/// Streaming source descriptor matching UE's FWorldPartitionStreamingSource.
#[derive(Clone, Debug, PartialEq)]
pub struct FWorldPartitionStreamingSource {
    pub name: String,
    pub location: [f64; 3],
    pub target_state: EStreamingSourceTargetState,
    pub blocking_source: bool,
    pub priority: i32,
}

impl Default for FWorldPartitionStreamingSource {
    /// Construct an activated non-blocking streaming source at world origin.
    fn default() -> Self {
        Self {
            name: "MainCamera".to_owned(),
            location: [0.; 3],
            target_state: EStreamingSourceTargetState::Activated,
            blocking_source: false,
            priority: 0,
        }
    }
}

/// Runtime cell grouping spatially or persistently loaded actors within a WorldPartition grid.
#[derive(Clone, Debug)]
pub struct UWorldPartitionRuntimeCell {
    pub name: String,
    pub grid_name: String,
    pub is_2d: bool,
    pub is_spatially_loaded: bool,
    pub bounds_min: [f64; 3],
    pub bounds_max: [f64; 3],
    pub cell_coords: [i32; 3],
    pub loading_range: f64,
    pub data_layers: Vec<String>,
    pub actor_indices: Vec<usize>,
    pub state: EWorldPartitionRuntimeCellState,
}

impl UWorldPartitionRuntimeCell {
    /// Measure Euclidean XY (2D grid) or XYZ (3D grid) distance from point to cell AABB.
    pub fn distance_to_point(&self, point: [f64; 3]) -> f64 {
        let clamped_axis = |i: usize| {
            let p = point[i];
            if p < self.bounds_min[i] {
                self.bounds_min[i] - p
            } else if p > self.bounds_max[i] {
                p - self.bounds_max[i]
            } else {
                0.
            }
        };
        let dx = clamped_axis(0);
        let dy = clamped_axis(1);
        let dz = if self.is_2d { 0. } else { clamped_axis(2) };
        (dx * dx + dy * dy + dz * dz).sqrt()
    }
}
