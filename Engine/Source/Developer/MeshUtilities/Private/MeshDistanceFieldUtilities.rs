use super::mesh_representation_common::Vector;
use std::array::from_fn;

const UNIQUE_DATA_BRICK_SIZE: u32 = 7;
const MAX_INDIRECTION_DIMENSION: u32 = 1024;

#[derive(Clone, Copy, Debug)]
pub struct FDistanceFieldVolumeData {
    pub local_space_mesh_bounds: [Vector; 2],
}

#[derive(Clone, Copy, Debug)]
pub struct FDistanceFieldBuildSettings {
    pub voxel_density: f32,
    pub max_per_mesh_resolution: u32,
    pub resolution_scale: f32,
}

impl Default for FDistanceFieldBuildSettings {
    /// Select the default distance field density and per-axis resolution cap.
    fn default() -> Self {
        Self {
            voxel_density: 0.2,
            max_per_mesh_resolution: 256,
            resolution_scale: 1.,
        }
    }
}

impl FDistanceFieldBuildSettings {
    /// Allow the full resolution budget only for an explicitly raised build scale.
    fn max_blocks(self) -> u32 {
        let limit = if self.resolution_scale <= 1. {
            self.max_per_mesh_resolution / 2
        } else {
            self.max_per_mesh_resolution
        };
        (limit.saturating_add(UNIQUE_DATA_BRICK_SIZE / 2) / UNIQUE_DATA_BRICK_SIZE)
            .clamp(1, MAX_INDIRECTION_DIMENSION - 1)
    }

    /// Derive the local bounds consumed by mesh card clustering before volume mip borders.
    pub fn build_bounds(
        self,
        [low, high]: [Vector; 2],
        mostly_two_sided: bool,
    ) -> Result<Option<FDistanceFieldVolumeData>, String> {
        let density = self.voxel_density * self.resolution_scale;
        if !density.is_finite() || self.voxel_density <= 0. || self.max_per_mesh_resolution == 0 {
            return Err(format!("Invalid distance field settings {self:?}"));
        }
        if self.resolution_scale <= 0. {
            return Ok(None);
        }
        let center: Vector = from_fn(|i| (low[i] + high[i]) * 0.5);
        let extent: Vector = from_fn(|i| ((high[i] - low[i]) * 0.5).max(1.));
        let mut min: Vector = from_fn(|i| center[i] - extent[i]);
        let mut max: Vector = from_fn(|i| center[i] + extent[i]);
        if mostly_two_sided {
            let blocks = self.max_blocks();
            let scale = density / UNIQUE_DATA_BRICK_SIZE as f32;
            for i in 0..3 {
                let size = max[i] - min[i];
                let dim = ((size * scale).round() as u32).clamp(1, blocks);
                // The two quarter-voxel borders truncate to zero in the integer brick extent.
                let texel = size / (dim * UNIQUE_DATA_BRICK_SIZE) as f32;
                min[i] -= texel;
                max[i] += texel;
            }
        }
        if (0..3).any(|i| low[i] > high[i] || !min[i].is_finite() || !max[i].is_finite()) {
            return Err("Invalid distance field source bounds".into());
        }
        Ok(Some(FDistanceFieldVolumeData {
            local_space_mesh_bounds: [min, max],
        }))
    }
}
