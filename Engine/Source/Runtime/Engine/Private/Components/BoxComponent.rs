use crate::sphere_component::{ECollisionResponse, FComponentPose, USphereComponent};
use crate::{
    body_instance::FBodyInstance, collision_profile::UCollisionProfile, level::ULevel,
    timeline::FScriptDelegate,
};
use core_uobject::{frame::FGeneratedClassData, package::FPackage, property::FPropertyTag};
use ue_core::transform::{FTransform, FVector};

pub struct UBoxComponent {
    pub component: i32,
    pub actor: i32,
    pub pose: FTransform,
    pub extent: FVector,
    pub overlaps_pawn: bool,
    pub(super) begin: Vec<FScriptDelegate>,
    pub(super) end: Vec<FScriptDelegate>,
}

struct FBoxTemplate {
    extent: FVector,
    pose: FComponentPose,
    body: FBodyInstance,
    enabled: bool,
}

impl FBoxTemplate {
    /// Merge only serialized overrides, retaining inherited geometry and channel settings.
    fn apply(&mut self, package: &FPackage, tags: &[FPropertyTag<'_>]) -> Result<(), String> {
        self.pose
            .apply(tags)
            .map_err(|e| format!("Box pose: {e}"))?;
        for tag in tags {
            match tag.name.as_str() {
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

impl UBoxComponent {
    /// Resolve inherited collision settings, attachment hierarchy and sparse delegate lists.
    pub(super) fn load(
        bytes: &[u8],
        map: &FPackage,
        layers: &[FGeneratedClassData],
        component: i32,
        world: FTransform,
        profiles: &UCollisionProfile,
    ) -> Result<Self, String> {
        let item = ULevel::export(map, component).map_err(|e| format!("Box export: {e}"))?;
        let mut shape = FBoxTemplate {
            extent: [32.; 3],
            pose: FComponentPose::new(),
            body: Default::default(),
            enabled: true,
        };
        let template = format!("{}_GEN_VARIABLE", item.name);
        for layer in layers {
            let package = &layer.package;
            if let Some(source) = package
                .exports
                .iter()
                .find(|e| e.name == template && package.object(e.class) == Ok("BoxComponent"))
            {
                let fields = FPropertyTag::read(&layer.bytes, package, source)
                    .map_err(|e| format!("Read {template}: {e}"))?;
                shape
                    .apply(package, &fields)
                    .map_err(|e| format!("Apply {template}: {e}"))?
            }
        }
        let fields =
            FPropertyTag::read(bytes, map, item).map_err(|e| format!("Box instance: {e}"))?;
        shape
            .apply(map, &fields)
            .map_err(|e| format!("Placed box: {e}"))?;
        let actor = ULevel::export(map, item.outer).map_err(|e| format!("Box owner: {e}"))?;
        let tags = FPropertyTag::read(bytes, map, actor).map_err(|e| format!("Box actor: {e}"))?;
        let root =
            ULevel::reference(&tags, "RootComponent").map_err(|e| format!("Box root: {e}"))?;
        let pose = if root == component {
            world
        } else {
            USphereComponent::world_pose(bytes, map, item.outer, root, world, shape.pose)
                .map_err(|e| format!("Attached box: {e}"))?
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
            actor: item.outer,
            component,
            pose,
            extent: std::array::from_fn(|i| shape.extent[i] * pose.scale[i].abs()),
            overlaps_pawn: shape.enabled
                && responses.response("Pawn") == ECollisionResponse::Overlap,
            begin: delegates("OnComponentBeginOverlap")
                .map_err(|e| format!("Begin overlap events: {e}"))?,
            end: delegates("OnComponentEndOverlap")
                .map_err(|e| format!("End overlap events: {e}"))?,
        })
    }
    /// Measure squared separation from the box in its rotated frame.
    fn distance_squared(&self, point: FVector) -> f64 {
        point
            .into_iter()
            .zip(self.extent)
            .map(|(p, e)| (p.abs() - e).max(0.).powi(2))
            .sum()
    }
    /// Minimize capsule-axis distance piecewise between crossings of the six box planes.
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
        if extent == 0. {
            return self.distance_squared(origin) <= radius * radius;
        }
        let mut cuts = [0.; 8];
        cuts[0] = -extent;
        cuts[1] = extent;
        let mut count = 2;
        for i in 0..3 {
            if axis[i].abs() <= f64::EPSILON {
                continue;
            }
            for side in [-self.extent[i], self.extent[i]] {
                let t = (side - origin[i]) / axis[i];
                if t > -extent && t < extent {
                    cuts[count] = t;
                    count += 1
                }
            }
        }
        cuts[..count].sort_unstable_by(f64::total_cmp);
        cuts[..count].windows(2).any(|pair| {
            let [a, b] = [pair[0], pair[1]];
            let mid = (a + b) * 0.5;
            let mut linear = 0.;
            let mut quadratic = 0.;
            for i in 0..3 {
                let sample = origin[i] + mid * axis[i];
                if sample.abs() > self.extent[i] {
                    let side = self.extent[i].copysign(sample);
                    linear += axis[i] * (origin[i] - side);
                    quadratic += axis[i] * axis[i];
                }
            }
            let t = if quadratic > 0. {
                (-linear / quadratic).clamp(a, b)
            } else {
                mid
            };
            self.distance_squared(std::array::from_fn(|i| origin[i] + axis[i] * t))
                <= radius * radius
        })
    }
}
