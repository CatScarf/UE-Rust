use crate::UWorld;
use chaos::{FCapsule, FMTDResult, FTriangleMeshImplicitObject};
use ue_core::transform::FVector;

impl UWorld {
    /// Compute a displacement that separates a pawn capsule from the blocking level geometry.
    pub fn encroaching_blocking_geometry(
        &self,
        capsule: FCapsule,
        location: FVector,
    ) -> Option<FVector> {
        let scene = self.geometry.as_ref()?;
        let mut contacts = Vec::<FMTDResult>::new();
        for (actor, shape) in self.actors.iter().zip(&scene.components) {
            let Some(instance) = shape else { continue };
            let mesh = FTriangleMeshImplicitObject {
                tree: &instance.tree,
                faces: &instance.faces,
            };
            if let Some(collision) = &instance.collision {
                collision.overlaps(mesh, capsule, location, &mut contacts)
            } else if actor.visible {
                mesh.overlap_filtered(
                    capsule,
                    location,
                    |_| true,
                    |contact| contacts.push(contact),
                )
            }
        }
        if contacts.is_empty() {
            return None;
        }
        contacts.sort_unstable_by(|a, b| b.distance.total_cmp(&a.distance));
        let mut result = [0.; 3];
        for _ in 0..8 {
            let largest = contacts
                .iter()
                .map(|contact| contact.resolve(&mut result))
                .fold(0., f64::max);
            if largest <= 1e-6 {
                break;
            }
        }
        Some(result)
    }

    /// Test vertical clearance first and only allow mirrored lateral candidates during spawn.
    pub fn find_teleport_spot(
        &self,
        capsule: FCapsule,
        location: FVector,
        begun_play: bool,
    ) -> Option<FVector> {
        let Some(delta) = self.encroaching_blocking_geometry(capsule, location) else {
            return Some(location);
        };
        let [x, y, z] = delta.map(|v| if v.abs() <= 1e-4 { 0. } else { v });
        let clear = |offset: FVector| {
            let point = std::array::from_fn(|i| location[i] + offset[i]);
            self.encroaching_blocking_geometry(capsule, point)
                .is_none()
                .then_some(point)
        };
        if z != 0.
            && let Some(point) = clear([0., 0., z])
        {
            return Some(point);
        }
        if x == 0. && y == 0. {
            return None;
        }
        let options = if x != 0. && y != 0. {
            [
                [x, y],
                [-x, y],
                [x, -y],
                [-x, -y],
                [y, x],
                [-y, x],
                [y, -x],
                [-y, -x],
            ]
        } else {
            let axis = if y == 0. { x } else { y };
            [
                [x, y],
                [-x, -y],
                [y, x],
                [-y, -x],
                [axis, axis],
                [axis, -axis],
                [-axis, axis],
                [-axis, -axis],
            ]
        };
        let count = if begun_play { 1 } else { options.len() };
        for height in [0., z].into_iter().take(if z == 0. { 1 } else { 2 }) {
            for &[dx, dy] in &options[..count] {
                if let Some(point) = clear([dx, dy, height]) {
                    return Some(point);
                }
            }
        }
        None
    }
}
