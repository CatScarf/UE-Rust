#[path = "../../Public/Chaos/GJK.rs"]
mod gjk;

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
                if let Some(face) = self.faces.get(id)
                    && let Some(hit) =
                        gjk::raycast(capsule, origin, dir, limit, face.map(|v| v.map(f64::from)))
                    && (nearest.is_none() || hit.distance < limit)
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
