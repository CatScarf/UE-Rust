/// Type of convex hull feature involved in a contact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EConvexFeatureType {
    Unknown,
    Vertex,
    Edge,
    Plane,
}

/// Indices identifying one feature on a convex shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FConvexFeature {
    pub object_index: i32,
    pub plane_index: i32,
    pub plane_feature_index: i32,
    pub feature_type: EConvexFeatureType,
}

impl Default for FConvexFeature {
    /// Construct an unset convex feature.
    fn default() -> Self {
        Self {
            object_index: -1,
            plane_index: -1,
            plane_feature_index: -1,
            feature_type: EConvexFeatureType::Unknown,
        }
    }
}
