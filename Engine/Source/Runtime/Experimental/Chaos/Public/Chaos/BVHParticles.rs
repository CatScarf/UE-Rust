use ue_core::transform::FVector;

use crate::{FAABB3, TBoundingVolumeHierarchy};

/// Particle point cloud backed by a bounding volume hierarchy over point bounds.
#[derive(Clone, Debug)]
pub struct FBVHParticles {
    points: Vec<FVector>,
    thickness: f64,
    max_levels: usize,
    bvh: TBoundingVolumeHierarchy,
}

impl Default for FBVHParticles {
    /// Construct an empty particle set with the default hierarchy depth.
    fn default() -> Self {
        Self::new()
    }
}

impl FBVHParticles {
    /// Construct an empty particle set with the default hierarchy depth.
    pub fn new() -> Self {
        Self {
            points: Vec::new(),
            thickness: 0.,
            max_levels: crate::bounding_volume_hierarchy::DEFAULT_MAX_LEVELS,
            bvh: TBoundingVolumeHierarchy::new(),
        }
    }

    /// Construct an empty particle set with an explicit hierarchy depth.
    pub fn with_max_levels(max_levels: usize) -> Result<Self, String> {
        let bvh = TBoundingVolumeHierarchy::with_max_levels(max_levels)?;
        Ok(Self {
            points: Vec::new(),
            thickness: 0.,
            max_levels,
            bvh,
        })
    }

    /// Set the symmetric bound expansion applied to every particle.
    pub fn set_thickness(&mut self, thickness: f64) -> Result<(), String> {
        if !thickness.is_finite() || thickness < 0. {
            return Err(format!("Invalid BVH particle thickness {thickness}"));
        }
        self.thickness = thickness;
        Ok(())
    }

    /// Return the symmetric bound expansion applied to every particle.
    pub fn thickness(&self) -> f64 {
        self.thickness
    }

    /// Count the stored particle positions.
    pub fn size(&self) -> usize {
        self.points.len()
    }

    /// Report whether the particle set is empty.
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// Remove every particle and clear the acceleration structure.
    pub fn clear(&mut self) {
        self.points.clear();
        self.bvh = TBoundingVolumeHierarchy::new();
    }

    /// Append one finite particle position and return its index.
    pub fn add_particle(&mut self, point: FVector) -> Result<usize, String> {
        if !point.iter().all(|value| value.is_finite()) {
            return Err(format!("Invalid BVH particle position {point:?}"));
        }
        self.points.push(point);
        Ok(self.points.len() - 1)
    }

    /// Move one particle position without rebuilding the hierarchy yet.
    pub fn set_x(&mut self, index: usize, point: FVector) -> Result<(), String> {
        if !point.iter().all(|value| value.is_finite()) {
            return Err(format!("Invalid BVH particle position {point:?}"));
        }
        let slot = self
            .points
            .get_mut(index)
            .ok_or_else(|| format!("BVH particle index {index} is out of range"))?;
        *slot = point;
        Ok(())
    }

    /// Read one particle position.
    pub fn get_x(&self, index: usize) -> Option<FVector> {
        self.points.get(index).copied()
    }

    /// Borrow every stored particle position.
    pub fn points(&self) -> &[FVector] {
        &self.points
    }

    /// Compute the expanded bounds of one particle position.
    fn particle_bounds(&self, point: FVector) -> FAABB3 {
        let mut bounds = FAABB3::from_point(point);
        if self.thickness > 0. {
            bounds.thicken(self.thickness);
        }
        bounds
    }

    /// Regenerate the hierarchy after particle positions or thickness changed.
    pub fn update_acceleration_structures(&mut self) -> Result<(), String> {
        let mut bounds = Vec::with_capacity(self.points.len());
        for (index, &point) in self.points.iter().enumerate() {
            if !point.iter().all(|value| value.is_finite()) {
                return Err(format!("Invalid BVH particle {index} position {point:?}"));
            }
            bounds.push(self.particle_bounds(point));
        }
        let bvh = TBoundingVolumeHierarchy::build(&bounds, self.max_levels)
            .map_err(|error| format!("Failed to build particle BVH: {error}"))?;
        self.bvh = bvh;
        Ok(())
    }

    /// Collect particle indices whose expanded bounds overlap a query AABB.
    pub fn find_all_intersections(&self, query: &FAABB3) -> Vec<usize> {
        self.bvh.find_all_intersections_box(query)
    }

    /// Collect particle indices whose expanded bounds contain a point.
    pub fn find_all_intersections_point(&self, point: FVector) -> Vec<usize> {
        self.bvh.find_all_intersections_point(point)
    }

    /// Collect particle indices whose expanded bounds a ray can reach.
    pub fn find_all_intersections_ray(
        &self,
        start: FVector,
        direction: FVector,
        length: f64,
    ) -> Vec<usize> {
        self.bvh
            .find_all_intersections_ray(start, direction, length)
    }

    /// Return the bounds covered by the current hierarchy.
    pub fn bounds(&self) -> Option<FAABB3> {
        self.bvh.bounds()
    }

    /// Borrow the backing hierarchy for diagnostics.
    pub fn bvh(&self) -> &TBoundingVolumeHierarchy {
        &self.bvh
    }
}
