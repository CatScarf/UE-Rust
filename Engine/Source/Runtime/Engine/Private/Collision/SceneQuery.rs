use crate::{UWorld, pawn::controller::FHitResult};
use ue_core::transform::FVector;

pub(crate) struct FPhysicsSweep<'a> {
    pub capsule: chaos::FCapsule,
    pub origin: FVector,
    pub dir: FVector,
    pub channel: &'a str,
}

pub struct FPhysicsRay<'a> {
    pub(crate) start: FVector,
    pub(crate) direction: FVector,
    end: FVector,
    length: f64,
    pub(crate) complex: bool,
    pub(crate) channel: &'a str,
}

#[derive(Clone, Copy)]
pub struct FSceneQueryHit {
    pub actor: i32,
    pub component: i32,
    pub item: i32,
    pub face: i32,
    pub result: FHitResult,
}

impl<'a> FPhysicsRay<'a> {
    /// Normalize a finite segment once before traversing actor bounds.
    pub fn segment(start: FVector, end: FVector, channel: &'a str, complex: bool) -> Option<Self> {
        let delta: FVector = std::array::from_fn(|i| end[i] - start[i]);
        let length = delta[0].hypot(delta[1]).hypot(delta[2]);
        if !length.is_finite() || length <= f64::EPSILON {
            return None;
        }
        Some(Self {
            start,
            end,
            channel,
            length,
            direction: delta.map(|v| v / length),
            complex,
        })
    }
}

impl UWorld {
    /// Resolve the nearest blocking map component and its local face and instance indices.
    pub fn line_trace_single_by_channel(
        &self,
        ray: &FPhysicsRay<'_>,
        accept: impl Fn(i32) -> bool,
    ) -> Option<FSceneQueryHit> {
        let mut nearest = None;
        let mut distance = ray.length;
        let level = self.partition.as_ref()?.persistent_level.as_ref()?;
        let geometry = self.geometry.as_ref()?;
        for (owner, (component, &actor)) in geometry
            .components
            .iter()
            .zip(&level.actor_exports)
            .enumerate()
        {
            let Some(shape) = component else { continue };
            if !accept(actor) {
                continue;
            }
            let Some(body) = &shape.collision else {
                continue;
            };
            let render = chaos::FTriangleMeshImplicitObject {
                tree: &shape.tree,
                faces: &shape.faces,
            };
            let Some(contact) = body.raycast(render, ray, distance) else {
                continue;
            };
            if nearest.is_some() && contact.hit.distance >= distance {
                continue;
            }
            distance = contact.hit.distance;
            let location = std::array::from_fn(|i| ray.start[i] + ray.direction[i] * distance);
            let result = FHitResult {
                actor: owner,
                start: ray.start,
                end: ray.end,
                depth: distance,
                time: distance / ray.length,
                location,
                normal: contact.hit.impact_normal,
            };
            nearest = Some(FSceneQueryHit {
                actor,
                component: contact.component,
                item: contact.item,
                face: contact.face,
                result,
            });
        }
        nearest
    }
}

pub(crate) struct FBoxQuery<'a> {
    pub start: FVector,
    pub end: FVector,
    pub half: FVector,
    pub rotation: ue_core::transform::FQuat,
    pub objects: Vec<&'a str>,
    pub complex: bool,
    pub direction: FVector,
}

impl FBoxQuery<'_> {
    /// Cast a rotated box against matching object types while retaining the winning primitive.
    pub fn sweep(
        &mut self,
        world: &UWorld,
        accept: impl Fn(i32) -> bool,
    ) -> Result<Option<FSceneQueryHit>, String> {
        let delta: FVector = std::array::from_fn(|i| self.end[i] - self.start[i]);
        let length = delta[0].hypot(delta[1]).hypot(delta[2]);
        if !length.is_finite() || self.half.iter().any(|v| !v.is_finite() || *v <= 0.) {
            return Err("Invalid box trace".into());
        }
        if length <= f64::EPSILON {
            return Err("Stationary box overlap requires a penetration query".into());
        }
        self.direction = delta.map(|v| v / length);
        let points: [FVector; 8] = std::array::from_fn(|index| {
            let corner = self.rotation.rotate(std::array::from_fn(|i| {
                if index & (1 << i) == 0 {
                    -self.half[i]
                } else {
                    self.half[i]
                }
            }));
            std::array::from_fn(|i| self.start[i] + corner[i])
        });
        let faces = [
            [0, 1, 3],
            [0, 3, 2],
            [4, 6, 7],
            [4, 7, 5],
            [0, 4, 5],
            [0, 5, 1],
            [2, 3, 7],
            [2, 7, 6],
            [0, 2, 6],
            [0, 6, 4],
            [1, 5, 7],
            [1, 7, 3],
        ];
        let cast = chaos::FConvexSweep::new(&points, &faces, self.direction)
            .map_err(|e| format!("Trace shape: {e}"))?;
        let level = world
            .partition
            .as_ref()
            .and_then(|p| p.persistent_level.as_ref())
            .ok_or("Missing collision level")?;
        let geometry = world
            .geometry
            .as_ref()
            .ok_or("Missing collision geometry")?;
        let mut limit = length;
        let mut result = None;
        for (owner, (component, &actor)) in geometry
            .components
            .iter()
            .zip(&level.actor_exports)
            .enumerate()
        {
            if !accept(actor) {
                continue;
            }
            let Some(shape) = component else { continue };
            let Some(body) = &shape.collision else {
                continue;
            };
            let render = chaos::FTriangleMeshImplicitObject {
                tree: &shape.tree,
                faces: &shape.faces,
            };
            if let Some(contact) = body.sweep_objects(render, self, &cast, limit) {
                limit = contact.hit.distance;
                let location = std::array::from_fn(|i| self.start[i] + self.direction[i] * limit);
                result = Some(FSceneQueryHit {
                    actor,
                    component: contact.component,
                    item: contact.item,
                    face: contact.face,
                    result: FHitResult {
                        actor: owner,
                        start: self.start,
                        end: self.end,
                        location,
                        normal: contact.hit.normal,
                        time: limit / length,
                        depth: limit,
                    },
                });
            }
        }
        Ok(result)
    }
}
