use ue_core::transform::FVector;

use crate::box3::FImplicitBox3;

/// Scaled wrapper around a box implicit object.
#[derive(Clone, Debug)]
pub struct TImplicitObjectScaled {
    pub object: FImplicitBox3,
    pub scale: FVector,
}

impl TImplicitObjectScaled {
    /// Construct a scaled wrapper with a positive scale vector.
    pub fn new(object: FImplicitBox3, scale: FVector) -> Result<Self, String> {
        if !scale.iter().all(|value| value.is_finite() && *value > 0.) {
            return Err(format!("Invalid implicit object scale {scale:?}"));
        }
        Ok(Self { object, scale })
    }

    /// Map a world point into the unscaled object space.
    fn to_object_space(&self, point: FVector) -> FVector {
        std::array::from_fn(|axis| point[axis] / self.scale[axis])
    }

    /// Return the signed distance from a world point to the scaled object.
    pub fn signed_distance(&self, point: FVector) -> f64 {
        let local = self.to_object_space(point);
        let minimum_scale = self.scale[0].min(self.scale[1]).min(self.scale[2]);
        self.object.signed_distance(local) * minimum_scale
    }

    /// Return the closest scaled object point to a world point.
    pub fn closest_point(&self, point: FVector) -> FVector {
        let local = self.to_object_space(point);
        let closest = self.object.closest_point(local);
        std::array::from_fn(|axis| closest[axis] * self.scale[axis])
    }

    /// Return the world-space AABB of the scaled object.
    pub fn get_bounding_box(&self) -> crate::bounding_volume::FAABB3 {
        let bounds = self.object.to_aabb();
        crate::bounding_volume::FAABB3::new(
            std::array::from_fn(|axis| bounds.min[axis] * self.scale[axis]),
            std::array::from_fn(|axis| bounds.max[axis] * self.scale[axis]),
        )
    }

    /// Intersect a ray with the scaled object.
    pub fn raycast(
        &self,
        start: FVector,
        direction: FVector,
        length: f64,
    ) -> Option<crate::bounding_volume::FAABBRaycast> {
        let local_start = self.to_object_space(start);
        let local_direction: FVector =
            std::array::from_fn(|axis| direction[axis] / self.scale[axis]);
        let minimum_scale = self.scale[0].min(self.scale[1]).min(self.scale[2]);
        self.object
            .raycast(local_start, local_direction, length / minimum_scale)
            .map(|hit| crate::bounding_volume::FAABBRaycast {
                entry: hit.entry * minimum_scale,
                exit: hit.exit * minimum_scale,
            })
    }
}

/// Generic scaled implicit object alias matching the upstream template name.
pub type FImplicitObjectScaled = TImplicitObjectScaled;
