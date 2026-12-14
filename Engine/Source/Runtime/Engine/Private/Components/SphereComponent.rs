use crate::{level::ULevel, pawn::controller::FHitResult};
use core_uobject::{frame::FGeneratedClassData, package::FPackage, property::FPropertyTag};
use std::collections::{BTreeMap, BTreeSet};
use ue_core::{
    archive::FArchive,
    transform::{FTransform, FVector},
};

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
    query: bool,
    default_response: ECollisionResponse,
    channels: BTreeMap<String, ECollisionResponse>,
}

struct FComponentPose {
    local: FTransform,
    absolute: [bool; 3],
    parent: i32,
}

impl FComponentPose {
    /// Begin with a scene component's default relative transform.
    fn new() -> Self {
        Self {
            local: FTransform::identity(),
            absolute: [false; 3],
            parent: 0,
        }
    }

    /// Override only the channels actually present in this archetype layer.
    fn apply(&mut self, tags: &[FPropertyTag<'_>]) -> Result<(), String> {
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

/// Read name-backed collision enums and channel names.
fn name(package: &FPackage, field: &FPropertyTag<'_>) -> Result<String, String> {
    package
        .names
        .resolve(&mut FArchive::new(field.data))
        .map_err(|e| format!("Collision {}: {e}", field.name))
}

/// Resolve channels through the nested BodyInstance response container.
fn fields<'a>(package: &FPackage, tag: &FPropertyTag<'a>) -> Result<Vec<FPropertyTag<'a>>, String> {
    FPropertyTag::fields(
        &mut FArchive::new(tag.data),
        &package.names,
        package.summary.property_version(),
    )
    .map_err(|e| format!("Decode {}: {e}", tag.name))
}

impl USphereComponent {
    /// Bind a sphere from an SCS template chain and the placed component export.
    pub(crate) fn load(
        bytes: &[u8],
        map: &FPackage,
        layers: &[FGeneratedClassData],
        component: i32,
        owner: usize,
        world: FTransform,
    ) -> Result<Self, String> {
        let item = ULevel::export(map, component).map_err(|e| format!("Sphere export: {e}"))?;
        let mut sphere = Self {
            actor: item.outer,
            owner,
            component,
            center: world.translation,
            radius: 32.,
            query: true,
            default_response: ECollisionResponse::Overlap,
            channels: BTreeMap::new(),
        };
        let mut pose = FComponentPose::new();
        let template = format!("{}_GEN_VARIABLE", item.name);
        for layer in layers {
            let package = &layer.package;
            if let Some(export) = package
                .exports
                .iter()
                .find(|e| e.name == template && package.object(e.class) == Ok("SphereComponent"))
            {
                let tags = FPropertyTag::read(&layer.bytes, package, export)
                    .map_err(|e| format!("Template {template}: {e}"))?;
                sphere
                    .apply(package, &tags, &mut pose)
                    .map_err(|e| format!("Apply {template}: {e}"))?;
            }
        }
        let tags = FPropertyTag::read(bytes, map, item)
            .map_err(|e| format!("Instance {}: {e}", item.name))?;
        sphere
            .apply(map, &tags, &mut pose)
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
    fn world_pose(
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
                "BodyInstance" => self
                    .body(package, field)
                    .map_err(|e| format!("Sphere body: {e}"))?,
                _ => {}
            }
        }
        Ok(())
    }

    /// Apply collision query flags and sparse channel responses.
    fn body(&mut self, package: &FPackage, body: &FPropertyTag<'_>) -> Result<(), String> {
        let tags = fields(package, body).map_err(|e| format!("Body properties: {e}"))?;
        for field in &tags {
            match field.name.as_str() {
                "CollisionProfileName" => {
                    let profile = name(package, field).map_err(|e| format!("Profile: {e}"))?;
                    self.default_response = match profile.as_str() {
                        "NoCollision" => ECollisionResponse::Ignore,
                        "BlockAll" | "BlockAllDynamic" | "Custom" => ECollisionResponse::Block,
                        "OverlapAll" | "OverlapAllDynamic" | "Trigger" => {
                            ECollisionResponse::Overlap
                        }
                        _ => return Err(format!("Unresolved collision profile {profile}")),
                    };
                    self.channels.clear();
                }
                "CollisionEnabled" => {
                    let mode = name(package, field).map_err(|e| format!("Collision mode: {e}"))?;
                    self.query = !matches!(
                        mode.rsplit("::").next(),
                        Some("NoCollision" | "PhysicsOnly" | "ProbeOnly")
                    );
                }
                _ => {}
            }
        }
        if let Some(responses) = tags.iter().find(|t| t.name == "CollisionResponses") {
            self.responses(package, responses)
                .map_err(|e| format!("Body channels: {e}"))?;
        }
        Ok(())
    }

    /// Read FResponseChannel entries keyed by their project trace channel names.
    fn responses(
        &mut self,
        package: &FPackage,
        container: &FPropertyTag<'_>,
    ) -> Result<(), String> {
        let entries =
            fields(package, container).map_err(|e| format!("Collision responses: {e}"))?;
        for array in entries.iter().filter(|f| f.name == "ResponseArray") {
            let rows = array
                .structures(
                    &package.names,
                    package.summary.property_version(),
                    "ResponseChannel",
                )
                .map_err(|e| format!("Response entries: {e}"))?;
            for row in rows {
                let channel = row
                    .iter()
                    .find(|t| t.name == "Channel")
                    .ok_or("Missing response channel")?;
                let channel = name(package, channel).map_err(|e| format!("Trace channel: {e}"))?;
                let response = if let Some(field) = row.iter().find(|t| t.name == "Response") {
                    let mode =
                        name(package, field).map_err(|e| format!("Response {channel}: {e}"))?;
                    match mode.as_str() {
                        "ECR_Block" => ECollisionResponse::Block,
                        "ECR_Overlap" => ECollisionResponse::Overlap,
                        "ECR_Ignore" => ECollisionResponse::Ignore,
                        _ => return Err(format!("Invalid collision response {mode}")),
                    }
                } else {
                    ECollisionResponse::Block
                };
                self.channels.insert(channel, response);
            }
        }
        Ok(())
    }

    /// Return the effective response after collision mode filtering.
    pub fn response(&self, channel: &str) -> ECollisionResponse {
        if !self.query {
            return ECollisionResponse::Ignore;
        }
        self.channels
            .get(channel)
            .copied()
            .unwrap_or(self.default_response)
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
