use crate::UWorld;
use ue_core::transform::FVector;

impl UWorld {
    /// Query simple collision for a detached convex while excluding its owning actor.
    pub(crate) fn sweep_convex(
        &self,
        owner: usize,
        query: &chaos::FConvexSweep<'_>,
        dir: FVector,
        mut length: f64,
    ) -> Option<chaos::FHit> {
        let geometry = self.geometry.as_ref()?;
        let mut best = None;
        for (index, shape) in geometry.components.iter().enumerate() {
            if owner == index {
                continue;
            }
            let Some(shape) = shape else { continue };
            let Some(body) = shape.collision.as_ref() else {
                continue;
            };
            let render = chaos::FTriangleMeshImplicitObject {
                tree: &shape.tree,
                faces: &shape.faces,
            };
            if let Some(hit) = body.sweep_convex(render, query, dir, length)
                && best.is_none_or(|old| hit.precedes(old, dir))
            {
                length = hit.distance;
                best = Some(hit)
            }
        }
        best
    }

    /// Select the nearest blocking triangle among the loaded runtime components.
    pub(crate) fn sweep_capsule(
        &self,
        capsule: chaos::FCapsule,
        origin: FVector,
        dir: FVector,
        length: f64,
    ) -> Option<chaos::FHit> {
        self.sweep_channel(capsule, origin, dir, length, "Pawn")
    }

    /// Apply channel filtering before choosing the earliest blocking time of impact.
    pub(crate) fn sweep_channel(
        &self,
        capsule: chaos::FCapsule,
        origin: FVector,
        dir: FVector,
        mut length: f64,
        channel: &str,
    ) -> Option<chaos::FHit> {
        let query = crate::scene_query::FPhysicsSweep {
            capsule,
            origin,
            dir,
            channel,
        };
        let geometry = self.geometry.as_ref()?;

        let mut nearest = None;
        for (actor, shape) in self.actors.iter().zip(&geometry.components) {
            let Some(shape) = shape else { continue };
            if shape.collision.is_none() && !actor.visible {
                continue;
            }
            let mesh = chaos::FTriangleMeshImplicitObject {
                tree: &shape.tree,
                faces: &shape.faces,
            };
            let contact = if let Some(body) = &shape.collision {
                body.sweep(mesh, &query, length)
            } else {
                mesh.sweep_geom(capsule, origin, dir, length)
            };
            if let Some(hit) = contact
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
        Ok(self
            .sweep_channel(capsule, start, dir, length, "Visibility")
            .map(|hit| {
                let point = std::array::from_fn(|i| {
                    start[i] + dir[i] * hit.distance - hit.normal[i] * radius
                });
                (point, hit.impact_normal)
            }))
    }
}
