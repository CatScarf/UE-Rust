use crate::{
    body::UBodySetup, collision_profile::FCollisionResponseContainer, mesh::Triangle,
    sphere_component::ECollisionResponse,
};
use geometry_core::TMeshAABBTree3;
use ue_core::transform::FTransform;

#[derive(Clone, Copy)]
pub(crate) struct FShapeHit {
    pub component: i32,
    pub item: i32,
    pub face: i32,
    pub hit: chaos::FHit,
}

#[derive(Clone)]
struct FShapeSpan {
    first: usize,
    end: usize,
    component: i32,
    instance: i32,
    pose: FTransform,
    responses: std::sync::Arc<FCollisionResponseContainer>,
    complex: bool,
    simple: bool,
}

#[derive(Default)]
pub(crate) struct FStaticMeshCollision {
    source: Vec<FShapeSpan>,
    simple: Vec<FShapeSpan>,
    local: Vec<[[f64; 3]; 3]>,
    faces: Vec<Triangle>,
    tree: TMeshAABBTree3,
}

pub(crate) struct FComponentShape<'a> {
    pub export: i32,
    pub instanced: bool,
    pub responses: FCollisionResponseContainer,
    pub setup: &'a UBodySetup,
    pub transforms: &'a [FTransform],
    pub triangles: usize,
}

impl FShapeSpan {
    /// Convert a packed triangle number back to a placed instance and local face.
    fn contact(&self, index: usize, hit: chaos::FHit, report_face: bool) -> FShapeHit {
        FShapeHit {
            component: self.component,
            item: self.instance,
            face: if report_face {
                (index - self.first) as i32
            } else {
                -1
            },
            hit,
        }
    }

    /// Discard disabled channels and shapes excluded by the mesh trace policy.
    fn accepts(&self, channel: &str, complex: bool) -> bool {
        (if complex { self.complex } else { self.simple })
            && self.responses.response(channel) == ECollisionResponse::Block
    }
}

impl FStaticMeshCollision {
    /// Keep per-instance face ranges alongside the renderer's merged geometry.
    pub fn append(&mut self, mut first: usize, shape: FComponentShape<'_>) -> Result<(), String> {
        let responses = std::sync::Arc::new(shape.responses);
        for (i, &transform) in shape.transforms.iter().enumerate() {
            if transform.scale.iter().any(|v| v.abs() < 1e-8) {
                continue;
            }
            let instance = if shape.instanced {
                i32::try_from(i).map_err(|e| format!("Instance index: {e}"))?
            } else {
                -1
            };
            let end = first
                .checked_add(shape.triangles)
                .ok_or("Shape triangle overflow")?;
            self.source.push(FShapeSpan {
                first,
                end,
                component: shape.export,
                instance,
                pose: transform,
                responses: responses.clone(),
                complex: !shape.setup.use_simple_as_complex,
                simple: shape.setup.use_complex_as_simple,
            });
            first = end;
            if shape.setup.use_complex_as_simple {
                continue;
            }
            let start = self.local.len();
            for hull in &shape.setup.hulls {
                for tri in &hull.indices {
                    let mut face = [[0.; 3]; 3];
                    for (dst, &src) in face.iter_mut().zip(tri) {
                        *dst = transform
                            .position(*hull.vertices.get(src).ok_or("Unknown convex vertex")?);
                    }
                    self.local.push(face);
                }
            }
            if self.local.len() > start {
                self.simple.push(FShapeSpan {
                    first: start,
                    end: self.local.len(),
                    component: shape.export,
                    instance,
                    pose: transform,
                    responses: responses.clone(),
                    complex: shape.setup.use_simple_as_complex,
                    simple: true,
                });
            }
        }
        Ok(())
    }

    /// Attach the saved simple convex collision independently of mesh section visibility.
    pub(crate) fn attach_convex(
        &mut self,
        component: i32,
        pose: FTransform,
        hulls: &[crate::convex::FKConvexElem],
    ) -> Result<(), String> {
        if hulls.is_empty() {
            return Ok(());
        }
        let source = self
            .source
            .iter()
            .rev()
            .find(|s| s.component == component)
            .ok_or("No procedural span for hulls")?;
        let first = self.local.len();
        for hull in hulls {
            for face in &hull.indices {
                self.local
                    .push(face.map(|i| pose.position(hull.vertices[i])));
            }
        }
        self.simple.push(FShapeSpan {
            first,
            end: self.local.len(),
            component,
            instance: -1,
            pose,
            responses: source.responses.clone(),
            complex: false,
            simple: true,
        });
        Ok(())
    }

    /// Test convex bodies against the collision representation chosen by each component.
    pub(crate) fn sweep_convex(
        &self,
        render: chaos::FTriangleMeshImplicitObject<'_>,
        query: &chaos::FConvexSweep<'_>,
        direction: [f64; 3],
        mut limit: f64,
    ) -> Option<chaos::FHit> {
        let simple = chaos::FTriangleMeshImplicitObject {
            tree: &self.tree,
            faces: &self.faces,
        };
        let mut best = None;
        for (mesh, spans) in [(simple, &self.simple), (render, &self.source)] {
            if spans.is_empty() {
                continue;
            }
            if let Some(hit) = query.cast(&mesh, limit, |index| {
                Self::span(spans, index).is_some_and(|s| s.accepts("PhysicsBody", false))
            }) && best.is_none_or(|old| hit.precedes(old, direction))
            {
                limit = hit.distance;
                best = Some(hit);
            }
        }
        best
    }

    /// Resolve object-filtered sweeps against simple or complex shapes without response masks.
    pub(crate) fn sweep_objects(
        &self,
        render: chaos::FTriangleMeshImplicitObject<'_>,
        query: &super::scene_query::FBoxQuery<'_>,
        cast: &chaos::FConvexSweep<'_>,
        mut limit: f64,
    ) -> Option<FShapeHit> {
        let simple = chaos::FTriangleMeshImplicitObject {
            tree: &self.tree,
            faces: &self.faces,
        };
        let mut best = None;
        for (mesh, spans) in [(simple, &self.simple), (render, &self.source)] {
            if spans.is_empty() {
                continue;
            }
            let Some((index, hit)) = cast.cast_indexed(&mesh, limit, |index| {
                Self::span(spans, index).is_some_and(|s| {
                    s.responses.query
                        && (if query.complex { s.complex } else { s.simple })
                        && query
                            .objects
                            .iter()
                            .any(|key| key.eq_ignore_ascii_case(&s.responses.object))
                })
            }) else {
                continue;
            };
            if best.is_none_or(|old: FShapeHit| hit.precedes(old.hit, query.direction)) {
                limit = hit.distance;
                best = Some(Self::span(spans, index)?.contact(index, hit, query.complex));
            }
        }
        best
    }

    /// Register independently enabled triangle sections under a single component identity.
    pub(crate) fn procedural(
        &mut self,
        mut first: usize,
        component: i32,
        pose: FTransform,
        responses: FCollisionResponseContainer,
        simple: bool,
        spans: &[(usize, bool)],
    ) -> Result<(), String> {
        let responses = std::sync::Arc::new(responses);
        for &(n, enabled) in spans {
            let end = first
                .checked_add(n)
                .ok_or("Procedural collision span overflow")?;
            self.source.push(FShapeSpan {
                first,
                end,
                component,
                instance: -1,
                pose,
                responses: responses.clone(),
                complex: enabled,
                simple: enabled && simple,
            });
            first = end;
        }
        Ok(())
    }

    /// Rebuild collision intervals for retained components and report the matching source triangles.
    pub(crate) fn retained(&self, skip: impl Fn(i32) -> bool) -> (Self, Vec<usize>) {
        let mut collision = Self::default();
        let mut indices = Vec::new();
        for span in self.source.iter().filter(|s| !skip(s.component)) {
            let start = indices.len();
            indices.extend(span.first..span.end);
            collision.source.push(FShapeSpan {
                first: start,
                end: indices.len(),
                ..span.clone()
            });
        }
        for span in self.simple.iter().filter(|s| !skip(s.component)) {
            let start = collision.local.len();
            collision
                .local
                .extend_from_slice(&self.local[span.first..span.end]);
            collision.simple.push(FShapeSpan {
                first: start,
                end: collision.local.len(),
                ..span.clone()
            });
        }
        (collision, indices)
    }

    /// Inherit channel responses when splitting a component into new collision ranges.
    pub(crate) fn responses(&self, id: i32) -> Option<FCollisionResponseContainer> {
        self.source
            .iter()
            .find(|s| s.component == id)
            .map(|s| s.responses.as_ref().clone())
    }

    /// Locate one non-instanced component's source triangles and original actor-space pose.
    pub(crate) fn component(&self, id: i32) -> Option<(std::ops::Range<usize>, FTransform)> {
        let span = self
            .source
            .iter()
            .find(|s| s.component == id && s.instance < 0)?;
        let end = self
            .source
            .iter()
            .rfind(|s| s.component == id && s.instance < 0)?
            .end;
        Some((span.first..end, span.pose))
    }

    /// Rebuild collision samples for changed components in the same pose as the render cache.
    pub(crate) fn animate(
        &mut self,
        parent: FTransform,
        poses: &std::collections::BTreeMap<i32, FTransform>,
    ) -> Result<(), String> {
        let mut faces = Vec::with_capacity(self.local.len());
        for span in &self.simple {
            let next = poses.get(&span.component);
            for tri in &self.local[span.first..span.end] {
                let face = tri.map(|p| {
                    let local = next.map_or(p, |pose| pose.position(span.pose.inverse_position(p)));
                    parent.position(local).map(|v| v as f32)
                });
                if !face.iter().flatten().all(|v| v.is_finite()) {
                    return Err(format!("Invalid collision on component {}", span.component));
                }
                faces.push(face)
            }
        }
        self.tree = TMeshAABBTree3::build(&faces);
        self.faces = faces;
        Ok(())
    }

    /// Refit the simple shape hierarchy from its actor-local points after editor movement.
    pub fn refit(&mut self, pose: FTransform) -> Result<(), String> {
        let mut faces = Vec::with_capacity(self.local.len());
        for tri in &self.local {
            let face = tri.map(|p| pose.position(p).map(|value| value as f32));
            if !face.iter().flatten().all(|v| v.is_finite()) {
                return Err("Invalid collision transform".into());
            }
            faces.push(face);
        }
        self.tree = TMeshAABBTree3::build(&faces);
        self.faces = faces;
        Ok(())
    }

    /// Locate the component covering a face while leaving text and editor overlays unbound.
    fn span(spans: &[FShapeSpan], index: usize) -> Option<&FShapeSpan> {
        let slot = spans.partition_point(|s| s.end <= index);
        spans.get(slot).filter(|s| s.first <= index)
    }

    /// Query the closest eligible face across simple and complex representations.
    pub fn raycast(
        &self,
        render: chaos::FTriangleMeshImplicitObject<'_>,
        ray: &super::scene_query::FPhysicsRay,
        limit: f64,
    ) -> Option<FShapeHit> {
        let simple = chaos::FTriangleMeshImplicitObject {
            tree: &self.tree,
            faces: &self.faces,
        };
        let mut best = None;
        let mut distance = limit;
        for (mesh, spans, report) in [
            (simple, &self.simple, false),
            (render, &self.source, ray.complex),
        ] {
            if spans.is_empty() {
                continue;
            }
            let accept = |index| {
                Self::span(spans, index).is_some_and(|s| s.accepts(ray.channel, ray.complex))
            };
            if let Some((index, hit)) =
                mesh.raycast_filtered(ray.start, ray.direction, distance, accept)
                && let Some(shape) = Self::span(spans, index)
            {
                distance = hit.distance;
                best = Some(shape.contact(index, hit, report));
            }
        }
        best
    }

    /// Collect penetration normals from the same shape set used for character movement.
    pub fn overlaps(
        &self,
        render: chaos::FTriangleMeshImplicitObject<'_>,
        capsule: chaos::FCapsule,
        origin: [f64; 3],
        contacts: &mut Vec<chaos::FMTDResult>,
    ) {
        let simple = chaos::FTriangleMeshImplicitObject {
            tree: &self.tree,
            faces: &self.faces,
        };
        for (mesh, spans) in [(simple, &self.simple), (render, &self.source)] {
            if spans.is_empty() {
                continue;
            }
            mesh.overlap_filtered(
                capsule,
                origin,
                |index| Self::span(spans, index).is_some_and(|s| s.accepts("Pawn", false)),
                |contact| contacts.push(contact),
            );
        }
    }

    /// Test the pawn capsule against only primitives configured to block its channel.
    pub fn sweep(
        &self,
        render: chaos::FTriangleMeshImplicitObject<'_>,
        query: &super::scene_query::FPhysicsSweep<'_>,
        limit: f64,
    ) -> Option<chaos::FHit> {
        let simple = chaos::FTriangleMeshImplicitObject {
            tree: &self.tree,
            faces: &self.faces,
        };
        let mut best = None;
        let mut distance = limit;
        for (mesh, spans) in [(simple, &self.simple), (render, &self.source)] {
            if spans.is_empty() {
                continue;
            }
            let accept =
                |index| Self::span(spans, index).is_some_and(|s| s.accepts(query.channel, false));
            if let Some(hit) =
                mesh.sweep_filtered(query.capsule, query.origin, query.dir, distance, accept)
                && best.is_none_or(|old| hit.precedes(old, query.dir))
            {
                distance = hit.distance;
                best = Some(hit);
            }
        }
        best
    }
}
