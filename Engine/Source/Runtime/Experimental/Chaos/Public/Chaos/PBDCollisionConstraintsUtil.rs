use std::collections::BTreeMap;

use ue_core::transform::FVector;

use crate::bounding_volume::FAABB3;
use crate::external_collision_data::{FBreakingData, FCollidingData};

/// Item that can be placed into the spatial hash by its world location.
pub trait SpatialHashItem {
    /// Return the world location used to compute the spatial hash cell.
    fn get_hash_location(&self) -> FVector;
}

impl SpatialHashItem for FVector {
    /// Return the particle position as the hash location.
    fn get_hash_location(&self) -> FVector {
        *self
    }
}

impl SpatialHashItem for FCollidingData {
    /// Return the collision event location as the hash location.
    fn get_hash_location(&self) -> FVector {
        self.location
    }
}

impl SpatialHashItem for FBreakingData {
    /// Return the breaking event location as the hash location.
    fn get_hash_location(&self) -> FVector {
        self.location
    }
}

/// Compute a spatial hash table mapping hash buckets to item indices.
pub fn compute_hash_table<T: SpatialHashItem>(
    items: &[T],
    bounds: &FAABB3,
    spatial_hash_radius: f64,
) -> Result<BTreeMap<i32, Vec<usize>>, String> {
    if !spatial_hash_radius.is_finite() || spatial_hash_radius <= 0. {
        return Err(format!("Invalid spatial hash radius {spatial_hash_radius}"));
    }
    if !bounds
        .min
        .iter()
        .chain(bounds.max.iter())
        .all(|value| value.is_finite())
    {
        return Err("Spatial hash bounds must be finite".into());
    }
    let mut table: BTreeMap<i32, Vec<usize>> = BTreeMap::new();
    for (index, item) in items.iter().enumerate() {
        let location = item.get_hash_location();
        if !location.iter().all(|value| value.is_finite()) {
            return Err(format!(
                "Spatial hash item {index} has a non-finite location"
            ));
        }
        let cells: [i64; 3] = std::array::from_fn(|axis| {
            ((location[axis] - bounds.min[axis]) / spatial_hash_radius).floor() as i64
        });
        let hash =
            ((cells[0] * 73_856_093) ^ (cells[1] * 19_349_663) ^ (cells[2] * 83_492_791)) as i32;
        table.entry(hash).or_default().push(index);
    }
    Ok(table)
}
