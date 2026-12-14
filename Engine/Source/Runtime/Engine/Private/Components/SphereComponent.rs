use crate::{
    body_instance::FBodyInstance,
    collision_profile::{FCollisionResponseContainer, UCollisionProfile},
};
use crate::{level::ULevel, pawn::controller::FHitResult};
use core_uobject::{frame::FGeneratedClassData, package::FPackage, property::FPropertyTag};
use std::collections::BTreeSet;
use ue_core::transform::{FTransform, FVector};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ECollisionResponse {
    Ignore,
    Overlap,
    Block,
}

#[derive(Clone, Debug)]
pub struct USphereComponent {
    pub actor: i32,
    pub owner: usize,
    pub component: i32,
    pub center: FVector,
    pub radius: f64,
    responses: FCollisionResponseContainer,
}

pub(crate) struct FComponentPose {
    local: FTransform,
    absolute: [bool; 3],
    parent: i32,
}

impl FComponentPose {
    /// Begin with a scene component's default relative transform.
    pub(crate) fn new() -> Self {
        Self {
            local: FTransform::identity(),
            absolute: [false; 3],
            parent: 0,
        }
    }

    /// Override only the channels actually present in this archetype layer.
    pub(crate) fn apply(&mut self, tags: &[FPropertyTag<'_>]) -> Result<(), String> {
        let (pose, absolute) =
            ULevel::transform(tags).map_err(|e| format!("Shape transform: {e}"))?;
        for tag in tags {
            match tag.name.as_str() {
                "RelativeLocation" => self.local.translation = pose.translation,
                "RelativeRotation" => self.local.rotation = pose.rotation,
                "RelativeScale3D" => self.local.scale = pose.scale,
                "bAbsoluteLocation" => self.absolute[0] = absolute[0],
                "bAbsoluteRotation" => self.absolute[1] = absolute[1],
                "bAbsoluteScale" => self.absolute[2] = absolute[2],
                "AttachParent" => {
                    self.parent = tag
                        .object_index()
                        .map_err(|e| format!("Shape parent: {e}"))?
                }
                _ => {}
            }
        }
        Ok(())
    }
}

impl USphereComponent {
    /// Resolve generated component names and older construction node variable references.
    pub(crate) fn shape_template<'a>(
        layer: &'a FGeneratedClassData,
        kind: &str,
        name: &str,
    ) -> Result<Option<&'a core_uobject::resource::FObjectExport>, String> {
        let package = &layer.package;
        let template = format!("{name}_GEN_VARIABLE");
        if let Some(export) = package
            .exports
            .iter()
            .find(|e| e.name == template && package.object(e.class) == Ok(kind))
        {
            return Ok(Some(export));
        }
        if package.summary.property_version() >= 1010 {
            return Ok(None);
        }
        let nodes = crate::instanced_static_mesh::construction_variables(&layer.bytes, package)
            .map_err(|e| format!("Legacy shape nodes: {e}"))?;
        for (index, variable) in nodes {
            if variable == name {
                let item =
                    ULevel::export(package, index).map_err(|e| format!("Template {index}: {e}"))?;
                if package.object(item.class) == Ok(kind) {
                    return Ok(Some(item));
                }
            }
        }
        Ok(None)
    }

    /// Bind a sphere from an SCS template chain and the placed component export.
    pub(crate) fn load(
        bytes: &[u8],
        map: &FPackage,
        layers: &[FGeneratedClassData],
        component: i32,
        owner: usize,
        world: FTransform,
        profiles: &UCollisionProfile,
    ) -> Result<Self, String> {
        let item = ULevel::export(map, component).map_err(|e| format!("Sphere export: {e}"))?;
        let mut sphere = Self {
            actor: item.outer,
            owner,
            component,
            center: world.translation,
            radius: 32.,
            responses: FCollisionResponseContainer::new(ECollisionResponse::Overlap),
        };
        let mut body = FBodyInstance::default();
        let mut pose = FComponentPose::new();
        let template = format!("{}_GEN_VARIABLE", item.name);
        for layer in layers {
            let package = &layer.package;
            if let Some(export) = Self::shape_template(layer, "SphereComponent", &item.name)
                .map_err(|e| format!("Sphere template: {e}"))?
            {
                let tags = FPropertyTag::read(&layer.bytes, package, export)
                    .map_err(|e| format!("Template {template}: {e}"))?;
                sphere
                    .apply(package, &tags, &mut pose, &mut body)
                    .map_err(|e| format!("Apply {template}: {e}"))?;
            }
        }
        let tags = FPropertyTag::read(bytes, map, item)
            .map_err(|e| format!("Instance {}: {e}", item.name))?;
        sphere
            .apply(map, &tags, &mut pose, &mut body)
            .map_err(|e| format!("Apply {}: {e}", item.name))?;
        let actor = ULevel::export(map, item.outer).map_err(|e| format!("Sphere owner: {e}"))?;
        let actor_tags =
            FPropertyTag::read(bytes, map, actor).map_err(|e| format!("Sphere actor: {e}"))?;
        let root = ULevel::reference(&actor_tags, "RootComponent")
            .map_err(|e| format!("Sphere root: {e}"))?;
        let transform = if root == component {
            world
        } else {
            Self::world_pose(bytes, map, item.outer, root, world, pose)
                .map_err(|e| format!("Sphere placement: {e}"))?
        };
        sphere.responses = body.resolve(profiles, "OverlapAllDynamic");
        sphere.center = transform.translation;
        sphere.radius *= transform
            .scale
            .into_iter()
            .map(f64::abs)
            .fold(f64::INFINITY, f64::min);
        if !sphere.radius.is_finite() || sphere.radius < 0. {
            return Err(format!("Invalid sphere radius {}", sphere.radius));
        }
        Ok(sphere)
    }

    /// Compose intermediate attachments without applying the actor root a second time.
    pub(crate) fn world_pose(
        bytes: &[u8],
        map: &FPackage,
        actor: i32,
        root: i32,
        world: FTransform,
        pose: FComponentPose,
    ) -> Result<FTransform, String> {
        let mut chain = vec![pose];
        let mut seen = BTreeSet::new();
        while let Some(parent) = chain
            .last()
            .map(|p| p.parent)
            .filter(|&p| p > 0 && p != root)
        {
            if !seen.insert(parent) {
                return Err(format!("Attachment cycle at {parent}"));
            }
            let item = ULevel::export(map, parent).map_err(|e| format!("Parent {parent}: {e}"))?;
            if item.outer != actor {
                return Err(format!("External attachment {parent}"));
            }
            let tags = FPropertyTag::read(bytes, map, item)
                .map_err(|e| format!("Parent fields {parent}: {e}"))?;
            let mut parent_pose = FComponentPose::new();
            parent_pose
                .apply(&tags)
                .map_err(|e| format!("Parent transform {parent}: {e}"))?;
            chain.push(parent_pose);
        }
        Ok(chain
            .into_iter()
            .rev()
            .fold(world, |p, c| p.child(c.local, c.absolute)))
    }

    /// Apply radius, body profile and transform overrides in serialization order.
    fn apply(
        &mut self,
        package: &FPackage,
        tags: &[FPropertyTag<'_>],
        pose: &mut FComponentPose,
        body: &mut FBodyInstance,
    ) -> Result<(), String> {
        pose.apply(tags).map_err(|e| format!("Sphere pose: {e}"))?;
        for field in tags {
            match field.name.as_str() {
                "SphereRadius" => {
                    self.radius = f32::from_le_bytes(
                        field
                            .data
                            .try_into()
                            .map_err(|e| format!("Sphere radius: {e}"))?,
                    )
                    .into()
                }
                "BodyInstance" => body
                    .apply(package, field)
                    .map_err(|e| format!("Sphere body: {e}"))?,
                _ => {}
            }
        }
        Ok(())
    }

    /// Return the effective response after archetype and project overrides.
    pub fn response(&self, channel: &str) -> ECollisionResponse {
        self.responses.response(channel)
    }

    /// Intersect a finite world-space segment with this scaled primitive.
    pub(crate) fn trace(&self, start: FVector, end: FVector) -> Option<(FHitResult, bool)> {
        let delta: FVector = std::array::from_fn(|i| end[i] - start[i]);
        let offset: FVector = std::array::from_fn(|i| start[i] - self.center[i]);
        let dot = |a: FVector, b: FVector| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let length_squared = dot(delta, delta);
        if length_squared <= f64::EPSILON || self.radius <= 0. {
            return None;
        }
        let projection = dot(delta, offset);
        let gap = dot(offset, offset) - self.radius * self.radius;
        let overlap = gap <= 0.;
        let time = if overlap {
            0.
        } else {
            if projection >= 0. {
                return None;
            }
            let discriminant = projection * projection - length_squared * gap;
            if discriminant < 0. {
                return None;
            }
            gap / (-projection + discriminant.sqrt())
        };
        if !(0.0..=1.).contains(&time) {
            return None;
        }
        let location = std::array::from_fn(|i| start[i] + time * delta[i]);
        let length = length_squared.sqrt();
        let normal = if overlap {
            delta.map(|v| -v / length)
        } else {
            std::array::from_fn(|i| (location[i] - self.center[i]) / self.radius)
        };
        Some((
            FHitResult {
                actor: self.owner,
                location,
                normal,
                start,
                end,
                depth: time * length,
                time,
            },
            overlap,
        ))
    }
}
