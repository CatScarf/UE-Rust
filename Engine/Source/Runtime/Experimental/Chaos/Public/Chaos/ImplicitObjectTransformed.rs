use ue_core::transform::{FQuat, FVector};

use crate::box3::FImplicitBox3;

/// Rigid transformed wrapper around a box implicit object.
#[derive(Clone, Debug)]
pub struct TImplicitObjectTransformed {
    pub object: FImplicitBox3,
    pub translation: FVector,
    pub rotation: FQuat,
    pub scale: FVector,
}

impl TImplicitObjectTransformed {
    /// Construct a transformed wrapper from an object and rigid transform.
    pub fn new(
        object: FImplicitBox3,
        translation: FVector,
        rotation: FQuat,
        scale: FVector,
    ) -> Result<Self, String> {
        if !translation.iter().all(|value| value.is_finite())
            || !scale.iter().all(|value| value.is_finite() && *value > 0.)
            || !rotation.0.iter().all(|value| value.is_finite())
        {
            return Err("Invalid implicit object transform".into());
        }
        Ok(Self {
            object,
            translation,
            rotation,
            scale,
        })
    }

    /// Map a world point into the object's local frame.
    fn to_local(&self, point: FVector) -> FVector {
        let offset: FVector = std::array::from_fn(|axis| point[axis] - self.translation[axis]);
        let rotated = self.rotation.inverse().rotate(offset);
        std::array::from_fn(|axis| rotated[axis] / self.scale[axis])
    }

    /// Map a local point back into world space.
    fn to_world(&self, point: FVector) -> FVector {
        let scaled: FVector = std::array::from_fn(|axis| point[axis] * self.scale[axis]);
        let rotated = self.rotation.rotate(scaled);
        std::array::from_fn(|axis| rotated[axis] + self.translation[axis])
    }

    /// Return the signed distance from a world point to the transformed object.
    pub fn signed_distance(&self, point: FVector) -> f64 {
        let local = self.to_local(point);
        let minimum_scale = self.scale[0].min(self.scale[1]).min(self.scale[2]);
        self.object.signed_distance(local) * minimum_scale
    }

    /// Return the closest transformed surface point to a world point.
    pub fn closest_point(&self, point: FVector) -> FVector {
        let local = self.to_local(point);
        self.to_world(self.object.closest_point(local))
    }

    /// Return the world-space AABB of the transformed object.
    pub fn get_bounding_box(&self) -> crate::bounding_volume::FAABB3 {
        let bounds = self.object.to_aabb();
        let minimum_scale = self.scale[0].min(self.scale[1]).min(self.scale[2]);
        let center = self.to_world([
            (bounds.min[0] + bounds.max[0]) * 0.5,
            (bounds.min[1] + bounds.max[1]) * 0.5,
            (bounds.min[2] + bounds.max[2]) * 0.5,
        ]);
        let half = (bounds.max[0] - bounds.min[0])
            .max(bounds.max[1] - bounds.min[1])
            .max(bounds.max[2] - bounds.min[2])
            * 0.5
            * minimum_scale;
        crate::bounding_volume::FAABB3::new(
            std::array::from_fn(|axis| center[axis] - half),
            std::array::from_fn(|axis| center[axis] + half),
        )
    }

    /// Intersect a ray with the transformed object.
    pub fn raycast(
        &self,
        start: FVector,
        direction: FVector,
        length: f64,
    ) -> Option<crate::bounding_volume::FAABBRaycast> {
        let local_start = self.to_local(start);
        let rotated_direction = self.rotation.inverse().rotate(direction);
        let local_direction: FVector =
            std::array::from_fn(|axis| rotated_direction[axis] / self.scale[axis]);
        let minimum_scale = self.scale[0].min(self.scale[1]).min(self.scale[2]);
        self.object
            .raycast(local_start, local_direction, length / minimum_scale)
            .map(|hit| crate::bounding_volume::FAABBRaycast {
                entry: hit.entry * minimum_scale,
                exit: hit.exit * minimum_scale,
            })
    }
}

/// Three-dimensional transformed implicit object alias.
pub type FImplicitObjectTransformed = TImplicitObjectTransformed;
