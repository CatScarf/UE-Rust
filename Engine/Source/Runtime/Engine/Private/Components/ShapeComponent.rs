use crate::sphere_component::{ECollisionResponse, FComponentPose, USphereComponent};
use crate::{
    body_instance::FBodyInstance, collision_profile::UCollisionProfile, level::ULevel,
    timeline::FScriptDelegate,
};
use core_uobject::{frame::FGeneratedClassData, package::FPackage, property::FPropertyTag};
use ue_core::transform::{FTransform, FVector};

pub struct FOverlapShape {
    pub component: i32,
    pub actor: i32,
    pub pose: FTransform,
    pub extent: FVector,
    pub(super) dynamic: bool,
    pub(super) parent: i32,
    pub(super) local: FTransform,
    capsule: bool,
    pub overlaps_pawn: bool,
    pub(super) begin: Vec<FScriptDelegate>,
    pub(super) end: Vec<FScriptDelegate>,
}

struct FShapeTemplate {
    extent: FVector,
    pose: FComponentPose,
    body: FBodyInstance,
    enabled: bool,
}

impl FShapeTemplate {
    /// Merge only serialized overrides, retaining inherited geometry and channel settings.
    fn apply(&mut self, package: &FPackage, tags: &[FPropertyTag<'_>]) -> Result<(), String> {
        self.pose
            .apply(tags)
            .map_err(|e| format!("Shape pose: {e}"))?;
        for tag in tags {
            match tag.name.as_str() {
                "CapsuleRadius" | "CapsuleHalfHeight" => {
                    let size = f32::from_le_bytes(
                        tag.data
                            .try_into()
                            .map_err(|e| format!("Invalid {}: {e}", tag.name))?,
                    ) as f64;
                    if !size.is_finite() || size < 0. {
                        return Err(format!("Invalid {} {size}", tag.name));
                    }
                    if tag.name == "CapsuleRadius" {
                        self.extent[0] = size;
                        self.extent[1] = size
                    } else {
                        self.extent[2] = size
                    }
                }
                "BoxExtent" => {
                    match tag.data.len() {
                        12 => {
                            for (v, bytes) in
                                self.extent.iter_mut().zip(tag.data.as_chunks::<4>().0)
                            {
                                *v = f32::from_le_bytes(*bytes).into()
                            }
                        }
                        24 => {
                            for (v, bytes) in
                                self.extent.iter_mut().zip(tag.data.as_chunks::<8>().0)
                            {
                                *v = f64::from_le_bytes(*bytes)
                            }
                        }
                        len => return Err(format!("Invalid box extent width {len}")),
                    }
                    if self.extent.iter().any(|v| !v.is_finite() || *v < 0.) {
                        return Err("Invalid box extent".into());
                    }
                }
                "BodyInstance" => self
                    .body
                    .apply(package, tag)
                    .map_err(|e| format!("Trigger body: {e}"))?,
                "bGenerateOverlapEvents" => self.enabled = tag.flags & 16 != 0,
                _ => {}
            }
        }
        Ok(())
    }
}

impl FOverlapShape {
    /// Resolve inherited collision settings, attachment hierarchy and sparse delegate lists.
    pub(super) fn load(
        bytes: &[u8],
        map: &FPackage,
        layers: &[FGeneratedClassData],
        component: i32,
        world: FTransform,
        profiles: &UCollisionProfile,
    ) -> Result<Self, String> {
        let item = ULevel::export(map, component).map_err(|e| format!("Shape export: {e}"))?;
        let kind = map
            .object(item.class)
            .map_err(|e| format!("Trigger class: {e}"))?;
        let capsule = kind == "CapsuleComponent";
        let mut shape = FShapeTemplate {
            extent: if capsule { [22., 22., 44.] } else { [32.; 3] },
            pose: FComponentPose::new(),
            body: Default::default(),
            enabled: true,
        };
        let template = format!("{}_GEN_VARIABLE", item.name);
        for layer in layers {
            let package = &layer.package;
            if let Some(source) = USphereComponent::shape_template(layer, kind, &item.name)
                .map_err(|e| format!("Shape template: {e}"))?
            {
                let fields = FPropertyTag::read(&layer.bytes, package, source)
                    .map_err(|e| format!("Read {template}: {e}"))?;
                shape
                    .apply(package, &fields)
                    .map_err(|e| format!("Apply {template}: {e}"))?
            }
        }
        let fields =
            FPropertyTag::read(bytes, map, item).map_err(|e| format!("Shape instance: {e}"))?;
        shape
            .apply(map, &fields)
            .map_err(|e| format!("Placed shape: {e}"))?;
        let actor = ULevel::export(map, item.outer).map_err(|e| format!("Shape owner: {e}"))?;
        let tags =
            FPropertyTag::read(bytes, map, actor).map_err(|e| format!("Shape actor: {e}"))?;
        let root =
            ULevel::reference(&tags, "RootComponent").map_err(|e| format!("Shape root: {e}"))?;
        let pose = if root == component {
            world
        } else {
            USphereComponent::world_pose(bytes, map, item.outer, root, world, shape.pose)
                .map_err(|e| format!("Attached shape: {e}"))?
        };
        let delegates = |name: &str| {
            fields
                .iter()
                .find(|field| field.name == name)
                .map(|field| FScriptDelegate::multicast(map, field))
                .transpose()
                .map(Option::unwrap_or_default)
        };
        let responses = shape.body.resolve(profiles, "OverlapAllDynamic");
        Ok(Self {
            dynamic: !capsule
                && shape.enabled
                && responses.response("WorldDynamic") == ECollisionResponse::Overlap,
            parent: ULevel::reference(&fields, "AttachParent")
                .map_err(|e| format!("Shape parent: {e}"))?,
            local: pose.relative_to(world),
            actor: item.outer,
            component,
            pose,
            capsule,
            extent: if capsule {
                let scale = pose
                    .scale
                    .into_iter()
                    .map(f64::abs)
                    .fold(f64::INFINITY, f64::min);
                let r = shape.extent[0] * scale;
                [r, r, (shape.extent[2] * scale).max(r)]
            } else {
                std::array::from_fn(|i| shape.extent[i] * pose.scale[i].abs())
            },
            overlaps_pawn: shape.enabled
                && responses.response("Pawn") == ECollisionResponse::Overlap,
            begin: delegates("OnComponentBeginOverlap")
                .map_err(|e| format!("Begin overlap events: {e}"))?,
            end: delegates("OnComponentEndOverlap")
                .map_err(|e| format!("End overlap events: {e}"))?,
        })
    }

    /// Treat a sphere as a capsule with a zero-length axis for exact pawn contacts.
    pub(super) fn sphere(
        bytes: &[u8],
        map: &FPackage,
        sphere: &USphereComponent,
        world: FTransform,
    ) -> Result<Option<Self>, String> {
        let item =
            ULevel::export(map, sphere.component).map_err(|e| format!("Sphere export: {e}"))?;
        let fields =
            FPropertyTag::read(bytes, map, item).map_err(|e| format!("Sphere tags: {e}"))?;
        let events = |key: &str| {
            fields
                .iter()
                .find(|t| t.name == key)
                .map(|field| FScriptDelegate::multicast(map, field))
                .transpose()
                .map(Option::unwrap_or_default)
        };
        let begin = events("OnComponentBeginOverlap").map_err(|e| format!("Sphere begin: {e}"))?;
        let end = events("OnComponentEndOverlap").map_err(|e| format!("Sphere end: {e}"))?;
        if (begin.is_empty() && end.is_empty())
            || fields
                .iter()
                .any(|t| t.name == "bGenerateOverlapEvents" && t.flags & 16 == 0)
        {
            return Ok(None);
        }
        let pose = FTransform {
            translation: sphere.center,
            ..FTransform::identity()
        };
        Ok(Some(Self {
            actor: sphere.actor,
            component: sphere.component,
            pose,
            capsule: true,
            extent: [sphere.radius; 3],
            local: pose.relative_to(world),
            parent: 0,
            dynamic: false,
            overlaps_pawn: sphere.response("Pawn") == ECollisionResponse::Overlap,
            begin,
            end,
        }))
    }

    /// Project the upright pawn segment into the local frame of the trigger.
    pub fn overlaps_capsule(&self, center: FVector, radius: f64, half_height: f64) -> bool {
        if !self.overlaps_pawn {
            return false;
        }
        let inverse = self.pose.rotation.inverse();
        let origin = inverse.rotate(std::array::from_fn(|i| {
            center[i] - self.pose.translation[i]
        }));
        let axis = inverse.rotate([0., 0., 1.]);
        let extent = (half_height - radius).max(0.);
        let (bounds, margin) = if self.capsule {
            let r = self.extent[0];
            ([0., 0., self.extent[2] - r], radius + r)
        } else {
            (self.extent, radius)
        };
        super::trigger::UBoxComponent { extent: bounds }
            .intersects_segment(origin, axis, extent, margin)
    }
}
