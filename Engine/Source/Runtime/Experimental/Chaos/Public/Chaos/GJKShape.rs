use ue_core::transform::{FTransform, FVector};

use crate::box3::FImplicitBox3;

/// Normalize a direction vector, returning zero for degenerate input.
fn normalized(value: FVector) -> FVector {
    let length = value[0].hypot(value[1]).hypot(value[2]);
    if length > 1e-18 {
        value.map(|component| component / length)
    } else {
        [0.; 3]
    }
}

/// GJK shape wrapper carrying an implicit box and margin.
#[derive(Clone, Debug)]
pub struct TGJKShape {
    pub shape: FImplicitBox3,
    pub margin: f64,
}

impl TGJKShape {
    /// Construct a GJK shape with a non-negative margin.
    pub fn new(shape: FImplicitBox3, margin: f64) -> Result<Self, String> {
        if !margin.is_finite() || margin < 0. {
            return Err(format!("Invalid GJK shape margin {margin}"));
        }
        Ok(Self { shape, margin })
    }

    /// Return the configured collision margin.
    pub fn get_margin(&self) -> f64 {
        self.margin
    }

    /// Report whether this GJK shape is convex.
    pub fn is_convex(&self) -> bool {
        true
    }

    /// Compute the support point along a direction, including additional margin.
    pub fn support_core(&self, direction: FVector, in_margin: f64) -> FVector {
        let unit = normalized(direction);
        let base = self.shape.support(direction);
        std::array::from_fn(|axis| base[axis] + unit[axis] * (self.margin + in_margin.max(0.)))
    }
}

/// GJK shape wrapper with a rigid transform into the query frame.
#[derive(Clone, Debug)]
pub struct TGJKShapeTransformed {
    pub shape: TGJKShape,
    pub transform: FTransform,
}

impl TGJKShapeTransformed {
    /// Construct a transformed GJK shape.
    pub fn new(shape: TGJKShape, transform: FTransform) -> Self {
        Self { shape, transform }
    }

    /// Return the rigid transform of this shape.
    pub fn get_transform(&self) -> FTransform {
        self.transform
    }

    /// Return the shape margin.
    pub fn get_margin(&self) -> f64 {
        self.shape.get_margin()
    }

    /// Report whether this GJK shape is convex.
    pub fn is_convex(&self) -> bool {
        true
    }

    /// Compute the transformed world-space support point along a direction.
    pub fn support_core(&self, direction: FVector, in_margin: f64) -> FVector {
        let local_direction = self.transform.rotation.inverse().rotate(direction);
        let local_support = self.shape.support_core(local_direction, in_margin);
        let scaled: FVector =
            std::array::from_fn(|axis| local_support[axis] * self.transform.scale[axis]);
        let rotated = self.transform.rotation.rotate(scaled);
        std::array::from_fn(|axis| rotated[axis] + self.transform.translation[axis])
    }
}

/// Core GJK shape compatibility alias.
pub type TGJKCoreShape = TGJKShape;
/// Transformed core GJK shape compatibility alias.
pub type TGJKCoreShapeTransformed = TGJKShapeTransformed;
