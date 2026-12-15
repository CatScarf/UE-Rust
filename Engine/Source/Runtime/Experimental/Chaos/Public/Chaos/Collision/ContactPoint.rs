use ue_core::transform::{FTransform, FVector};

use crate::collision_one_shot_manifolds::FContactPointManifold;

/// Kind of feature pair that generated a contact point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EContactPointType {
    Unknown,
    VertexPlane,
    EdgeEdge,
    PlaneVertex,
    VertexVertex,
}

/// Contact point data stored in shape-local coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TContactPoint {
    pub shape_contact_points: [FVector; 2],
    pub shape_contact_normal: FVector,
    pub phi: f64,
    pub face_index: i32,
    pub contact_type: EContactPointType,
    pub local_triangle_edge_index: i8,
}

impl Default for TContactPoint {
    /// Construct an unset contact point with the invalid phi sentinel.
    fn default() -> Self {
        Self {
            shape_contact_points: [[0.; 3]; 2],
            shape_contact_normal: [0.; 3],
            phi: f64::MAX,
            face_index: -1,
            contact_type: EContactPointType::Unknown,
            local_triangle_edge_index: -1,
        }
    }
}

impl TContactPoint {
    /// Report whether the contact point has valid separation data.
    pub fn is_set(&self) -> bool {
        self.phi != f64::MAX
    }
}

/// 64-bit contact point alias.
pub type FContactPoint = TContactPoint;
/// 32-bit contact point alias.
pub type FContactPointf = TContactPoint;

/// Per-manifold-point flag bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FManifoldPointFlags {
    pub bits: u8,
}

impl FManifoldPointFlags {
    /// Clear all manifold point flags.
    pub fn reset(&mut self) {
        self.bits = 0;
    }

    /// Report whether the point was disabled by edge pruning.
    pub fn is_disabled(&self) -> bool {
        self.bits & 1 != 0
    }

    /// Report whether the point was restored from the previous frame.
    pub fn was_restored(&self) -> bool {
        self.bits & 2 != 0
    }

    /// Report whether static friction anchor data is present.
    pub fn has_static_friction_anchor(&self) -> bool {
        self.bits & 8 != 0
    }
}

/// One point in a contact manifold, with solver bookkeeping fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FManifoldPoint {
    pub contact_point: FContactPointf,
    pub flags: FManifoldPointFlags,
    pub target_phi: f32,
    pub initial_phi: f32,
    pub shape_anchor_points: [FVector; 2],
    pub initial_shape_contact_points: [FVector; 2],
}

impl Default for FManifoldPoint {
    /// Construct an empty manifold point.
    fn default() -> Self {
        Self {
            contact_point: TContactPoint::default(),
            flags: FManifoldPointFlags::default(),
            target_phi: 0.,
            initial_phi: 0.,
            shape_anchor_points: [[0.; 3]; 2],
            initial_shape_contact_points: [[0.; 3]; 2],
        }
    }
}

/// Convert a world-space collision manifold into shape-local contact point data.
pub fn contact_point_from_manifold(
    manifold: &FContactPointManifold,
    transform1: &FTransform,
    transform2: &FTransform,
) -> TContactPoint {
    let Some(point) = manifold
        .points
        .iter()
        .min_by(|left, right| left.separation.total_cmp(&right.separation))
    else {
        return TContactPoint::default();
    };
    let local1_offset: FVector =
        std::array::from_fn(|axis| point.location[axis] - transform1.translation[axis]);
    let local2_offset: FVector =
        std::array::from_fn(|axis| point.location[axis] - transform2.translation[axis]);
    TContactPoint {
        shape_contact_points: [
            transform1.rotation.inverse().rotate(local1_offset),
            transform2.rotation.inverse().rotate(local2_offset),
        ],
        shape_contact_normal: transform2.rotation.inverse().rotate(manifold.normal),
        phi: point.separation,
        face_index: -1,
        contact_type: EContactPointType::Unknown,
        local_triangle_edge_index: -1,
    }
}
