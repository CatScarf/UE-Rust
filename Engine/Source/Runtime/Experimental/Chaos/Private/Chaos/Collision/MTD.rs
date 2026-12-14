use super::{FCapsule, FTriangleMeshImplicitObject, gjk};

#[derive(Clone, Copy, Debug)]
pub struct FMTDResult {
    pub direction: [f64; 3],
    pub distance: f64,
}

impl FMTDResult {
    /// Project an accumulated displacement onto the admissible side of this contact.
    pub fn resolve(self, offset: &mut [f64; 3]) -> f64 {
        let along = offset
            .iter()
            .zip(self.direction)
            .map(|(x, y)| x * y)
            .sum::<f64>();
        let correction = (self.distance - along).max(0.);
        for (x, n) in offset.iter_mut().zip(self.direction) {
            *x += correction * n
        }
        correction
    }
}

impl FTriangleMeshImplicitObject<'_> {
    /// Visit overlapping triangles within the bounds of a stationary vertical capsule.
    pub fn overlap_filtered(
        &self,
        capsule: FCapsule,
        origin: [f64; 3],
        accept: impl Fn(usize) -> bool,
        mut visit: impl FnMut(FMTDResult),
    ) {
        if !(capsule.radius > 0.
            && capsule.half_height >= capsule.radius
            && capsule.half_height.is_finite())
            || !origin.iter().all(|v| v.is_finite())
        {
            return;
        }
        let extent = [
            capsule.radius as f32,
            capsule.radius as f32,
            capsule.half_height as f32,
        ];
        self.tree
            .sweep(origin.map(|v| v as f32), [0.; 3], extent, 0., |index| {
                if accept(index)
                    && let Some(tri) = self.faces.get(index)
                    && let Some(contact) =
                        gjk::overlap(capsule, origin, tri.map(|p| p.map(f64::from)))
                {
                    visit(contact)
                }
                0.
            });
    }
}
