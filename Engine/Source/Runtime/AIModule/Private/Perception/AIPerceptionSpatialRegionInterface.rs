use ue_core::transform::FVector;

/// Spatial region target interface matching UE 6 IAIPerceptionSpatialRegionInterface.
pub trait IAIPerceptionSpatialRegionInterface {
    /// Return owning actor or object key for self-pair filtering.
    fn get_perception_owner_id(&self) -> u64;

    /// Return world-space bounding sphere `(center, radius)` of this spatial region.
    fn get_spatial_region_bounds(&self) -> (FVector, f32);
}
