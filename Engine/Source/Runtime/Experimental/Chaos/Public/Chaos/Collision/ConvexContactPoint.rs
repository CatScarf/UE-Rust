use ue_core::transform::FVector;

use crate::contact_point::EContactPointType;
use crate::convex_feature::{EConvexFeatureType, FConvexFeature};

/// Contact point produced between two convex features.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TConvexContactPoint {
    pub features: [FConvexFeature; 2],
    pub shape_contact_points: [FVector; 2],
    pub shape_contact_normal: FVector,
    pub phi: f64,
}

impl Default for TConvexContactPoint {
    /// Construct an unset convex contact point.
    fn default() -> Self {
        Self {
            features: [FConvexFeature::default(); 2],
            shape_contact_points: [[0.; 3]; 2],
            shape_contact_normal: [0.; 3],
            phi: f64::MAX,
        }
    }
}

impl TConvexContactPoint {
    /// Clear the contact point back to the unset state.
    pub fn reset(&mut self) {
        self.phi = f64::MAX;
    }

    /// Report whether the contact point has valid separation data.
    pub fn is_set(&self) -> bool {
        self.phi != f64::MAX
    }

    /// Convert the feature pair into the public contact point type.
    pub fn get_contact_point_type(&self) -> EContactPointType {
        if !self.is_set() {
            return EContactPointType::Unknown;
        }
        if self.features[0].feature_type == EConvexFeatureType::Unknown
            || self.features[1].feature_type == EConvexFeatureType::Unknown
        {
            return EContactPointType::Unknown;
        }
        if self.features[1].feature_type == EConvexFeatureType::Plane {
            return EContactPointType::VertexPlane;
        }
        if self.features[0].feature_type == EConvexFeatureType::Plane {
            return EContactPointType::PlaneVertex;
        }
        EContactPointType::EdgeEdge
    }
}

/// Double precision convex contact point alias.
pub type FConvexContactPoint = TConvexContactPoint;
/// Single precision convex contact point alias.
pub type FConvexContactPointf = TConvexContactPoint;
