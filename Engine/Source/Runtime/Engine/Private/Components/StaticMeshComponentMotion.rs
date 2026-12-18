use super::{FStaticMeshInstance, FTangentTriangle, Triangle, scene_proxy::FDisplacedMesh};
use crate::spline_mesh_component::USplineMeshComponent;
use std::collections::BTreeMap;
use ue_core::transform::FTransform;

pub(super) struct FComponentMotion {
    faces: Vec<Triangle>,
    normals: Vec<Triangle>,
    tangents: Vec<FTangentTriangle>,
    poses: BTreeMap<i32, FTransform>,
    splines: BTreeMap<i32, USplineMeshComponent>,
}

impl FComponentMotion {
    /// Compare the actual pose channels before invalidating cached vertex and shadow data.
    fn matches(&self, next: &BTreeMap<i32, FTransform>) -> bool {
        self.poses.len() == next.len()
            && next.iter().all(|(component, pose)| {
                self.poses.get(component).is_some_and(|old| {
                    old.translation == pose.translation
                        && old.scale == pose.scale
                        && old.rotation.0 == pose.rotation.0
                })
            })
    }
    /// Map an orthogonal mesh axis between signed bases independently of scale magnitude.
    fn direction(axis: [f32; 3], old: FTransform, next: FTransform) -> [f32; 3] {
        let local = old.rotation.inverse().rotate(axis.map(f64::from));
        next.rotation
            .rotate(std::array::from_fn(|i| {
                local[i] * old.scale[i].signum() * next.scale[i].signum()
            }))
            .map(|v| v as f32)
    }

    /// Transform the affected triangle interval without moving adjacent mesh or text sections.
    fn reproject(
        &mut self,
        first: usize,
        end: usize,
        parent: FTransform,
        source: FTransform,
        target: FTransform,
    ) -> Result<(), String> {
        let before = parent.child(source, [false; 3]);
        let after = parent.child(target, [false; 3]);
        let handedness = before
            .scale
            .iter()
            .chain(&after.scale)
            .map(|s| s.signum())
            .product::<f64>() as f32;
        let faces = self
            .faces
            .get_mut(first..end)
            .ok_or("Component range exceeds mesh")?;
        for face in faces {
            for point in face {
                let actor = parent.inverse_position(point.map(f64::from));
                let local = source.inverse_position(actor);
                *point = parent.position(target.position(local)).map(|x| x as f32);
                if !point.iter().all(|x| x.is_finite()) {
                    return Err("Non-finite transformed component vertex".into());
                }
            }
        }
        if let Some(normals) = self.normals.get_mut(first..end) {
            for axis in normals.iter_mut().flatten() {
                *axis = Self::direction(*axis, before, after);
            }
        }
        if let Some(tangents) = self.tangents.get_mut(first..end) {
            for tangent in tangents.iter_mut().flatten() {
                let [x, y, z, w] = *tangent;
                let [x, y, z] = Self::direction([x, y, z], before, after);
                *tangent = [x, y, z, w * handedness]
            }
        }
        Ok(())
    }
    /// Keep the reference pose in sync when text changes on an animated actor.
    pub(super) fn replace_labels(
        &mut self,
        first: usize,
        faces: &[Triangle],
        normals: &[Triangle],
        tangents: &[FTangentTriangle],
    ) {
        self.faces.truncate(first);
        self.normals.truncate(first);
        self.tangents.truncate(first);
        self.faces.extend_from_slice(&faces[first..]);
        self.normals.extend_from_slice(&normals[first..]);
        self.tangents.extend_from_slice(&tangents[first..]);
    }

    /// Compute world bounds across both animated and stationary components.
    fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        for point in self.faces.iter().flatten() {
            for i in 0..3 {
                low[i] = low[i].min(point[i]);
                high[i] = high[i].max(point[i]);
            }
        }
        (
            std::array::from_fn(|i| (low[i] + high[i]) * 0.5),
            std::array::from_fn(|i| high[i] - low[i]),
        )
    }
}

impl FStaticMeshInstance {
    /// Apply all component edits to one actor in a single geometry revision.
    pub(crate) fn update_components(
        &mut self,
        parent: FTransform,
        poses: &BTreeMap<i32, FTransform>,
        splines: &BTreeMap<i32, USplineMeshComponent>,
    ) -> Result<(), String> {
        if self
            .motion
            .as_ref()
            .map_or(poses.is_empty() && splines.is_empty(), |old| {
                old.matches(poses) && old.splines == *splines
            })
        {
            return Ok(());
        }
        let base = self.motion.get_or_insert_with(|| {
            Box::new(FComponentMotion {
                faces: self.faces.clone(),
                normals: self.normals.clone(),
                tangents: self.tangents.clone(),
                poses: BTreeMap::new(),
                splines: BTreeMap::new(),
            })
        });
        let mut frame = FComponentMotion {
            faces: base.faces.clone(),
            normals: base.normals.clone(),
            tangents: base.tangents.clone(),
            poses: BTreeMap::new(),
            splines: BTreeMap::new(),
        };
        let body = self.collision.as_mut().ok_or("No component ranges")?;
        for (&component, &pose) in poses {
            let (range, source) = body
                .component(component)
                .ok_or_else(|| format!("Missing component {component} in {}", self.package))?;
            frame
                .reproject(range.start, range.end, parent, source, pose)
                .map_err(|e| format!("Reproject component {component}: {e}"))?;
        }
        for (&id, params) in splines {
            let source = self
                .spline_sources
                .get(&id)
                .ok_or_else(|| format!("No original spline mesh {id}"))?;
            let (range, initial) = body
                .component(id)
                .ok_or_else(|| format!("Missing spline interval {id}"))?;
            let pose = poses.get(&id).copied().unwrap_or(initial);
            let faces = frame
                .faces
                .get_mut(range.clone())
                .ok_or("Spline faces out of bounds")?;
            let normals = frame.normals.get_mut(range.clone()).unwrap_or_default();
            let tangents = frame.tangents.get_mut(range).unwrap_or_default();
            source
                .apply(params, parent, pose, faces, normals, tangents)
                .map_err(|e| format!("Spline {id}: {e}"))?;
        }
        let (center, size) = frame.bounds();
        let displaced = FDisplacedMesh::build(
            super::scene_proxy::FDisplacementSource {
                sections: &self.sections,
                faces: &frame.faces,
                normals: &frame.normals,
                tangents: &self.tangents,
                uv: &self.uv0,
                extra_uvs: &self.extra_uvs,
                colors: &self.vertex_colors,
                center,
                size,
                local_bounds: self.local_bounds,
                transform: self.transform,
            },
            None,
        )
        .map_err(|e| format!("Component vertex offsets: {e}"))?;
        body.animate(parent, poses)
            .map_err(|e| format!("Component collision: {e}"))?;
        base.poses.clone_from(poses);
        base.splines.clone_from(splines);
        self.center = center;
        self.size = size;
        self.faces = frame.faces;
        self.normals = frame.normals;
        self.tangents = frame.tangents;
        self.displaced = displaced;
        self.tree = geometry_core::TMeshAABBTree3::build(&self.faces);
        self.positions.take();
        self.packed.take();
        for section in &mut self.sections {
            section.invalidate()
        }
        self.position_revision = self.position_revision.wrapping_add(1);
        if poses.is_empty() && splines.is_empty() {
            self.motion = None
        }
        Ok(())
    }
}
