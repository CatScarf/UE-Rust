#[path = "ConvexBuilder.rs"]
pub mod convex_builder;
#[path = "Collision/ConvexTriangleSweep.rs"]
mod convex_sweep;
#[path = "../../Public/Chaos/GJK.rs"]
mod gjk;
pub use convex_sweep::FConvexSweep;
#[path = "Collision/MTD.rs"]
mod mtd;
pub use mtd::FMTDResult;
#[path = "../../Public/Chaos/AABBTree.rs"]
pub mod aabb_tree;
#[path = "../../Public/Chaos/BoundingVolume.rs"]
pub mod bounding_volume;
#[path = "../../Public/Chaos/BoundingVolumeHierarchy.rs"]
pub mod bounding_volume_hierarchy;
#[path = "../../Public/Chaos/Box.rs"]
pub mod box3;
#[path = "../../Public/Chaos/BVHParticles.rs"]
pub mod bvh_particles;
#[path = "../../Public/Chaos/Capsule.rs"]
pub mod capsule;
#[path = "../../Public/Chaos/ConvexContact.rs"]
mod convex_contact;
#[path = "../../Public/Chaos/ConvexHull.rs"]
pub mod convex_hull;
#[path = "../../Public/Chaos/CollisionOneShotManifolds.rs"]
pub mod one_shot_manifolds;
#[path = "TriangleMeshRaycast.rs"]
mod raycast;
pub use aabb_tree::{FAABBTree, FAABBTreeConfig, FAABBTreeStats, TAABBTree};
pub use bounding_volume::{FAABB3, FAABBRaycast, FSphere3};
pub use bounding_volume_hierarchy::{FBVHNode, TBoundingVolumeHierarchy};
pub use box3::FBox3;
pub use bvh_particles::FBVHParticles;
pub use convex_hull::FConvexHull;
pub use one_shot_manifolds::{FCollisionShape, FContactPoint, FManifold};

use geometry_core::TMeshAABBTree3;

#[derive(Clone, Copy, Debug)]
pub struct FCapsule {
    pub radius: f64,
    pub half_height: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct FHit {
    pub distance: f64,
    pub normal: [f64; 3],
    pub impact_normal: [f64; 3],
}

impl FHit {
    /// Prefer the face opposing motion when a sweep touches two sides of a shared edge.
    pub fn precedes(&self, other: Self, direction: [f64; 3]) -> bool {
        if (self.distance - other.distance).abs() > 1e-6 {
            return self.distance < other.distance;
        }
        let approach = |hit: Self| {
            hit.impact_normal
                .into_iter()
                .zip(direction)
                .map(|(n, d)| n * d)
                .sum::<f64>()
        };
        approach(*self) < approach(other)
    }
}

pub struct FTriangleMeshImplicitObject<'a> {
    pub tree: &'a TMeshAABBTree3,
    pub faces: &'a [[[f32; 3]; 3]],
}

impl FTriangleMeshImplicitObject<'_> {
    /// Traverse the expanded hierarchy and retain the first blocking capsule contact.
    pub fn sweep_geom(
        &self,
        capsule: FCapsule,
        origin: [f64; 3],
        direction: [f64; 3],
        length: f64,
    ) -> Option<FHit> {
        self.sweep_filtered(capsule, origin, direction, length, |_| true)
    }

    /// Reject faces belonging to non-blocking components before the narrow phase.
    pub fn sweep_filtered(
        &self,
        capsule: FCapsule,
        origin: [f64; 3],
        direction: [f64; 3],
        length: f64,
        accept: impl Fn(usize) -> bool,
    ) -> Option<FHit> {
        if !(capsule.radius > 0.
            && capsule.half_height >= capsule.radius
            && length >= 0.
            && length.is_finite())
        {
            return None;
        }
        let norm = direction[0].hypot(direction[1]).hypot(direction[2]);
        if !norm.is_finite() || norm == 0. {
            return None;
        }
        let dir = direction.map(|v| v / norm);
        let mut nearest = None;
        let mut limit = length;
        self.tree.sweep(
            origin.map(|x| x as f32),
            dir.map(|x| x as f32),
            [
                capsule.radius as f32,
                capsule.radius as f32,
                capsule.half_height as f32,
            ],
            length as f32,
            |id| {
                if accept(id)
                    && let Some(face) = self.faces.get(id)
                    && let Some(hit) =
                        gjk::raycast(capsule, origin, dir, limit, face.map(|v| v.map(f64::from)))
                    && nearest.is_none_or(|old: FHit| hit.precedes(old, dir))
                {
                    nearest = Some(hit);
                    limit = hit.distance;
                }
                limit as f32
            },
        );
        nearest
    }
}
