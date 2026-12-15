use ue_core::transform::FVector;

use crate::bounding_volume::{FAABB3, FAABBRaycast};
use crate::box3::FImplicitBox3;

/// Union of box implicit shapes.
#[derive(Clone, Debug, Default)]
pub struct FImplicitObjectUnion {
    pub children: Vec<FImplicitBox3>,
}

impl FImplicitObjectUnion {
    /// Construct a union from one or more box shapes.
    pub fn new(children: Vec<FImplicitBox3>) -> Result<Self, String> {
        if children.is_empty() {
            return Err("Implicit object union requires at least one child".into());
        }
        Ok(Self { children })
    }

    /// Append one child box shape.
    pub fn add_object(&mut self, object: FImplicitBox3) {
        self.children.push(object);
    }

    /// Return the number of child shapes.
    pub fn num_objects(&self) -> usize {
        self.children.len()
    }

    /// Return the minimum signed distance across all children.
    pub fn signed_distance(&self, point: FVector) -> f64 {
        self.children
            .iter()
            .map(|child| child.signed_distance(point))
            .fold(f64::INFINITY, f64::min)
    }

    /// Return the closest union surface point to a world point.
    pub fn closest_point(&self, point: FVector) -> FVector {
        let mut best_point = self.children[0].closest_point(point);
        let mut best_distance = f64::INFINITY;
        for child in &self.children {
            let candidate = child.closest_point(point);
            let offset: FVector = std::array::from_fn(|axis| point[axis] - candidate[axis]);
            let distance = offset[0].hypot(offset[1]).hypot(offset[2]);
            if distance < best_distance {
                best_distance = distance;
                best_point = candidate;
            }
        }
        best_point
    }

    /// Return the union bounding box enclosing all children.
    pub fn get_bounding_box(&self) -> FAABB3 {
        let mut minimum = [f64::INFINITY; 3];
        let mut maximum = [f64::NEG_INFINITY; 3];
        for child in &self.children {
            let bounds = child.to_aabb();
            for axis in 0..3 {
                minimum[axis] = minimum[axis].min(bounds.min[axis]);
                maximum[axis] = maximum[axis].max(bounds.max[axis]);
            }
        }
        FAABB3::new(minimum, maximum)
    }

    /// Intersect a ray with the nearest child shape.
    pub fn raycast(&self, start: FVector, direction: FVector, length: f64) -> Option<FAABBRaycast> {
        let mut best: Option<FAABBRaycast> = None;
        for child in &self.children {
            if let Some(hit) = child.raycast(start, direction, length)
                && best.is_none_or(|current| hit.entry < current.entry)
            {
                best = Some(hit);
            }
        }
        best
    }
}
