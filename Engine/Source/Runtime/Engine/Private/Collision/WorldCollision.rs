use crate::UWorld;
use ue_core::transform::FVector;

impl UWorld {
    /// Select the nearest blocking triangle among the loaded runtime components.
    pub(crate) fn sweep_capsule(
        &self,
        capsule: chaos::FCapsule,
        origin: FVector,
        dir: FVector,
        mut length: f64,
    ) -> Option<chaos::FHit> {
        let geometry = self.geometry.as_ref()?;

        let mut nearest = None;
        for (actor, shape) in self.actors.iter().zip(&geometry.components) {
            let Some(shape) = shape else { continue };
            if !actor.visible {
                continue;
            }
            let mesh = chaos::FTriangleMeshImplicitObject {
                tree: &shape.tree,
                faces: &shape.faces,
            };
            if let Some(hit) = mesh.sweep_geom(capsule, origin, dir, length)
                && nearest.is_none_or(|old| hit.precedes(old, dir))
            {
                length = hit.distance;
                nearest = Some(hit);
            }
        }
        nearest
    }
}

impl control_rig::IRigWorld for UWorld {
    /// Convert a visibility-channel sphere sweep to a surface contact in world coordinates.
    fn sphere_trace(
        &self,
        start: FVector,
        end: FVector,
        radius: f64,
        channel: &str,
    ) -> Result<Option<(FVector, FVector)>, String> {
        if channel != "TraceTypeQuery1" || radius <= 0. || !radius.is_finite() {
            return Err(format!("Unsupported trace {channel}, radius {radius}"));
        }
        let delta: FVector = std::array::from_fn(|i| end[i] - start[i]);
        let length = delta[0].hypot(delta[1]).hypot(delta[2]);
        if !length.is_finite() || length <= f64::EPSILON {
            return Err("Degenerate rig trace".into());
        }
        let dir = delta.map(|v| v / length);
        let capsule = chaos::FCapsule {
            radius,
            half_height: radius,
        };
        Ok(self.sweep_capsule(capsule, start, dir, length).map(|hit| {
            let point =
                std::array::from_fn(|i| start[i] + dir[i] * hit.distance - hit.normal[i] * radius);
            (point, hit.impact_normal)
        }))
    }
}
