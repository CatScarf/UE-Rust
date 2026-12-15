use ue_core::transform::FVector;

use crate::bounding_volume::{FAABB3, FAABBRaycast};

/// One entry in a spatial acceleration collection bucket.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TSpatialAccelerationBucketEntry {
    pub payload: usize,
    pub bounds: FAABB3,
}

/// Flat collection of spatial acceleration bucket entries.
#[derive(Clone, Debug, Default)]
pub struct TSpatialAccelerationCollection {
    entries: Vec<TSpatialAccelerationBucketEntry>,
}

impl TSpatialAccelerationCollection {
    /// Construct an empty spatial acceleration collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the number of entries in the collection.
    pub fn num_elements(&self) -> usize {
        self.entries.len()
    }

    /// Add one payload with bounds, rejecting duplicates.
    pub fn add_element(&mut self, payload: usize, bounds: FAABB3) -> Result<(), String> {
        if self.entries.iter().any(|entry| entry.payload == payload) {
            return Err(format!(
                "Spatial acceleration payload {payload} already exists"
            ));
        }
        self.entries
            .push(TSpatialAccelerationBucketEntry { payload, bounds });
        Ok(())
    }

    /// Remove one payload and report whether it existed.
    pub fn remove_element(&mut self, payload: usize) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.payload != payload);
        self.entries.len() != before
    }

    /// Update the bounds of one payload.
    pub fn update_element(&mut self, payload: usize, bounds: FAABB3) -> Result<bool, String> {
        let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.payload == payload)
        else {
            return Ok(false);
        };
        entry.bounds = bounds;
        Ok(true)
    }

    /// Return the bounds stored for one payload.
    pub fn get_bounds(&self, payload: usize) -> Option<FAABB3> {
        self.entries
            .iter()
            .find(|entry| entry.payload == payload)
            .map(|entry| entry.bounds)
    }

    /// Visit every stored payload index.
    pub fn visit_all_spatial_indices<F>(&self, mut visitor: F)
    where
        F: FnMut(usize),
    {
        for entry in &self.entries {
            visitor(entry.payload);
        }
    }

    /// Raycast every stored bounds entry and invoke the visitor for hits.
    pub fn raycast<F>(&self, start: FVector, direction: FVector, length: f64, mut visitor: F)
    where
        F: FnMut(usize, FAABBRaycast),
    {
        for entry in &self.entries {
            if let Some(hit) = entry.bounds.raycast(start, direction, length) {
                visitor(entry.payload, hit);
            }
        }
    }

    /// Sweep an AABB query against every entry and invoke the visitor for overlaps.
    pub fn sweep<F>(
        &self,
        start: FVector,
        direction: FVector,
        length: f64,
        query_half_extents: FVector,
        mut visitor: F,
    ) where
        F: FnMut(usize),
    {
        let direction_length = direction[0].hypot(direction[1]).hypot(direction[2]);
        let normalized = if direction_length > 1e-12 {
            direction.map(|value| value / direction_length)
        } else {
            [0.; 3]
        };
        let end: FVector = std::array::from_fn(|axis| start[axis] + normalized[axis] * length);
        for entry in &self.entries {
            let mut overlaps = true;
            for axis in 0..3 {
                let sweep_min = start[axis].min(end[axis]) - query_half_extents[axis];
                let sweep_max = start[axis].max(end[axis]) + query_half_extents[axis];
                if sweep_max < entry.bounds.min[axis] || sweep_min > entry.bounds.max[axis] {
                    overlaps = false;
                    break;
                }
            }
            if overlaps {
                visitor(entry.payload);
            }
        }
    }
}
