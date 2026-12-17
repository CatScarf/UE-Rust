use crate::{partition::FWorldPartitionActorDesc, post_process_volume::FVolumeBounds};
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::{archive::FArchive, transform::FTransform};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FCullDistanceSizePair {
    pub size: f32,
    pub cull_distance: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FCullDistanceVolume {
    pub enabled: bool,
    pub cull_distances: Vec<FCullDistanceSizePair>,
}

impl Default for FCullDistanceVolume {
    /// Initialize native ACullDistanceVolume defaults before applying serialized tags.
    fn default() -> Self {
        Self {
            enabled: true,
            cull_distances: vec![
                FCullDistanceSizePair {
                    size: 0.,
                    cull_distance: 0.,
                },
                FCullDistanceSizePair {
                    size: 10000.,
                    cull_distance: 0.,
                },
            ],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FPhysicsVolume {
    pub terminal_velocity: f32,
    pub priority: i32,
    pub fluid_friction: f32,
    pub water_volume: bool,
    pub physics_on_contact: bool,
    pub pain_causing: bool,
    pub damage_per_sec: f32,
    pub pain_interval: f32,
    pub entry_pain: bool,
}

impl Default for FPhysicsVolume {
    /// Initialize native APhysicsVolume and APainCausingVolume defaults.
    fn default() -> Self {
        Self {
            terminal_velocity: 4000.,
            priority: 0,
            fluid_friction: 0.3,
            water_volume: false,
            physics_on_contact: false,
            pain_causing: false,
            damage_per_sec: 1.,
            pain_interval: 1.,
            entry_pain: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ELevelVolumeKind {
    Blocking,
    CullDistance,
    LightmassImportance,
    LightmassCharacterIndirectDetail,
    PainCausing,
    Physics,
    PrecomputedVisibility,
    PrecomputedVisibilityOverride,
}

impl ELevelVolumeKind {
    /// Map supported level volume actor classes to their runtime volume role.
    pub fn from_class(class: &str) -> Option<Self> {
        match class {
            "BlockingVolume" => Some(Self::Blocking),
            "CullDistanceVolume" => Some(Self::CullDistance),
            "LightmassImportanceVolume" => Some(Self::LightmassImportance),
            "LightmassCharacterIndirectDetailVolume" => {
                Some(Self::LightmassCharacterIndirectDetail)
            }
            "PainCausingVolume" => Some(Self::PainCausing),
            "PhysicsVolume" => Some(Self::Physics),
            "PrecomputedVisibilityVolume" => Some(Self::PrecomputedVisibility),
            "PrecomputedVisibilityOverrideVolume" => Some(Self::PrecomputedVisibilityOverride),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct FLevelVolume {
    pub kind: ELevelVolumeKind,
    pub label: String,
    pub guid: [u32; 4],
    pub bounds: Option<FVolumeBounds>,
    pub cull_distance: Option<FCullDistanceVolume>,
    pub physics: Option<FPhysicsVolume>,
}

impl FLevelVolume {
    /// Decode a scalar float tag while rejecting NaN or infinite distances.
    fn scalar(tag: &FPropertyTag<'_>) -> Result<f32, String> {
        if tag.types.first().map(String::as_str) != Some("FloatProperty") || tag.data.len() != 4 {
            return Err(format!("Expected float for {}", tag.name));
        }
        let value = f32::from_le_bytes(
            tag.data
                .try_into()
                .map_err(|_| format!("Invalid float width for {}", tag.name))?,
        );
        if !value.is_finite() {
            return Err(format!("Non-finite volume scalar {}", tag.name));
        }
        Ok(value)
    }

    /// Decode a packed boolean property tag.
    fn flag(tag: &FPropertyTag<'_>) -> Result<bool, String> {
        if tag.types.first().map(String::as_str) == Some("BoolProperty") && tag.data.is_empty() {
            Ok(tag.flags & 16 != 0)
        } else {
            Err(format!("Invalid volume flag {}", tag.name))
        }
    }

    /// Decode ACullDistanceVolume pairs and enabled switch from actor properties.
    fn read_cull_distance(
        package: &FPackage,
        tags: &[FPropertyTag<'_>],
    ) -> Result<FCullDistanceVolume, String> {
        let mut volume = FCullDistanceVolume::default();
        for tag in tags {
            match tag.name.as_str() {
                "bEnabled" => volume.enabled = Self::flag(tag)?,
                "CullDistances" => {
                    let entries = tag
                        .structures(&package.names, package.summary.ue5, "CullDistanceSizePair")
                        .map_err(|e| format!("Read CullDistances: {e}"))?;
                    volume.cull_distances.clear();
                    for fields in entries {
                        let mut pair = FCullDistanceSizePair {
                            size: 0.,
                            cull_distance: 0.,
                        };
                        for field in fields {
                            match field.name.as_str() {
                                "Size" => pair.size = Self::scalar(&field)?,
                                "CullDistance" => pair.cull_distance = Self::scalar(&field)?,
                                _ => {}
                            }
                        }
                        volume.cull_distances.push(pair);
                    }
                }
                _ => {}
            }
        }
        Ok(volume)
    }

    /// Decode APhysicsVolume and APainCausingVolume fields from serialized actor properties.
    fn read_physics(tags: &[FPropertyTag<'_>], pain: bool) -> Result<FPhysicsVolume, String> {
        let mut volume = FPhysicsVolume {
            pain_causing: pain,
            ..FPhysicsVolume::default()
        };
        for tag in tags {
            match tag.name.as_str() {
                "TerminalVelocity" => volume.terminal_velocity = Self::scalar(tag)?,
                "Priority" if tag.data.len() == 4 => {
                    volume.priority = FArchive::new(tag.data)
                        .i32("Priority")
                        .map_err(|e| format!("Read PhysicsVolume.Priority: {e}"))?;
                }
                "FluidFriction" => volume.fluid_friction = Self::scalar(tag)?,
                "bWaterVolume" => volume.water_volume = Self::flag(tag)?,
                "bPhysicsOnContact" => volume.physics_on_contact = Self::flag(tag)?,
                "bPainCausing" => volume.pain_causing = Self::flag(tag)?,
                "DamagePerSec" => volume.damage_per_sec = Self::scalar(tag)?,
                "PainInterval" => volume.pain_interval = Self::scalar(tag)?,
                "bEntryPain" => volume.entry_pain = Self::flag(tag)?,
                _ => {}
            }
        }
        Ok(volume)
    }

    /// Read any supported level AVolume actor and compute its oriented world bounds.
    pub(crate) fn read(
        bytes: &[u8],
        package: Option<&FPackage>,
        desc: &FWorldPartitionActorDesc,
        transform: FTransform,
    ) -> Result<Option<Self>, String> {
        let Some(kind) = ELevelVolumeKind::from_class(&desc.class) else {
            return Ok(None);
        };
        let owned;
        let package = match package {
            Some(pkg) => pkg,
            None => {
                owned = FPackage::read(bytes).map_err(|e| format!("Read volume package: {e}"))?;
                &owned
            }
        };
        let tags = crate::AActor::actor_fields(package, bytes, desc.guid, &desc.class)
            .map_err(|e| format!("Read volume {}: {e}", desc.label))?;
        let bounds = FVolumeBounds::from_desc(desc, transform);
        let cull_distance = (kind == ELevelVolumeKind::CullDistance)
            .then(|| Self::read_cull_distance(package, &tags))
            .transpose()?;
        let physics = matches!(
            kind,
            ELevelVolumeKind::Physics | ELevelVolumeKind::PainCausing
        )
        .then(|| Self::read_physics(&tags, kind == ELevelVolumeKind::PainCausing))
        .transpose()?;
        Ok(Some(Self {
            kind,
            label: desc.label.clone(),
            guid: desc.guid,
            bounds,
            cull_distance,
            physics,
        }))
    }

    /// Return whether an oriented brush encompasses the queried world position.
    pub fn encompasses(&self, point: [f32; 3]) -> bool {
        self.bounds
            .as_ref()
            .is_some_and(|b| b.distance(point) <= 0.)
    }

    /// Match ACullDistanceVolume::GetPrimitiveMaxDrawDistances for one component center and radius.
    pub fn cull_distance_for(
        &self,
        center: [f32; 3],
        sphere_radius: f32,
        current: f32,
    ) -> Option<f32> {
        let cull = self.cull_distance.as_ref()?;
        if !cull.enabled || cull.cull_distances.is_empty() || !self.encompasses(center) {
            return None;
        }
        let primitive_size = sphere_radius * 2.;
        let mut best_error = f32::MAX;
        let mut best_distance = 0.;
        for pair in &cull.cull_distances {
            let error = (primitive_size - pair.size).abs();
            if error < best_error {
                best_error = error;
                best_distance = pair.cull_distance;
            }
        }
        Some(if current > 0. {
            current.min(best_distance)
        } else {
            best_distance
        })
    }
}
