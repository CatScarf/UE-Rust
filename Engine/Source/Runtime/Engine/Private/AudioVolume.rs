use crate::partition::FWorldPartitionActorDesc;
use crate::post_process_volume::FVolumeBounds;
use core_uobject::{package::FPackage, property::FPropertyTag};
use std::path::PathBuf;
use ue_core::{archive::FArchive, transform::FTransform};

#[derive(Clone, Debug)]
pub struct UReverbEffect {
    pub normalize: bool,
    pub density: f32,
    pub diffusion: f32,
    pub gain: f32,
    pub gain_hf: f32,
    pub decay_time: f32,
    pub decay_hf_ratio: f32,
    pub reflections_gain: f32,
    pub reflections_delay: f32,
    pub late_gain: f32,
    pub late_delay: f32,
    pub air_absorption_gain_hf: f32,
}

impl Default for UReverbEffect {
    /// Initialize UE default reverb effect acoustic parameters.
    fn default() -> Self {
        Self {
            normalize: true,
            density: 1.0,
            diffusion: 1.0,
            gain: 0.32,
            gain_hf: 0.89,
            decay_time: 1.49,
            decay_hf_ratio: 0.83,
            reflections_gain: 0.05,
            reflections_delay: 0.007,
            late_gain: 1.26,
            late_delay: 0.011,
            air_absorption_gain_hf: 0.994,
        }
    }
}

impl UReverbEffect {
    /// Decode a standalone ReverbEffect asset from its serialized property tags.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let pkg = FPackage::read(bytes).map_err(|e| format!("Read ReverbEffect: {e}"))?;
        let asset = pkg
            .exports
            .iter()
            .find(|e| e.asset && pkg.object(e.class) == Ok("ReverbEffect"))
            .ok_or("Missing ReverbEffect export")?;
        let tags = FPropertyTag::read(bytes, &pkg, asset)
            .map_err(|e| format!("Read ReverbEffect tags: {e}"))?;
        let mut effect = Self::default();
        for tag in &tags {
            if tag.name == "bNormalize" {
                effect.normalize = tag.flags & 16 != 0;
                continue;
            }
            let target = match tag.name.as_str() {
                "Density" => &mut effect.density,
                "Diffusion" => &mut effect.diffusion,
                "Gain" => &mut effect.gain,
                "GainHF" => &mut effect.gain_hf,
                "DecayTime" => &mut effect.decay_time,
                "DecayHFRatio" => &mut effect.decay_hf_ratio,
                "ReflectionsGain" => &mut effect.reflections_gain,
                "ReflectionsDelay" => &mut effect.reflections_delay,
                "LateGain" => &mut effect.late_gain,
                "LateDelay" => &mut effect.late_delay,
                "AirAbsorptionGainHF" => &mut effect.air_absorption_gain_hf,
                _ => continue,
            };
            *target = scalar(tag)?;
        }
        Ok(effect)
    }
}

#[derive(Clone, Debug)]
pub struct FReverbSettings {
    pub apply_reverb: bool,
    pub reverb_effect: Option<String>,
    pub resolved_effect: Option<UReverbEffect>,
    pub volume: f32,
    pub fade_time: f32,
}

impl Default for FReverbSettings {
    /// Initialize UE default reverb zone settings.
    fn default() -> Self {
        Self {
            apply_reverb: true,
            reverb_effect: None,
            resolved_effect: None,
            volume: 0.5,
            fade_time: 2.0,
        }
    }
}

impl FReverbSettings {
    /// Read serialized FReverbSettings fields from an AudioVolume Settings struct.
    fn read_fields(package: &FPackage, fields: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let mut settings = Self::default();
        for tag in fields {
            match tag.name.as_str() {
                "bApplyReverb" => settings.apply_reverb = tag.flags & 16 != 0,
                "ReverbEffect" => {
                    let index = tag
                        .object_index()
                        .map_err(|e| format!("ReverbEffect reference: {e}"))?;
                    if index != 0 {
                        settings.reverb_effect = package
                            .imported_package(index)
                            .map_err(|e| format!("ReverbEffect package: {e}"))?
                            .map(str::to_owned);
                    }
                }
                "Volume" => settings.volume = scalar(tag)?,
                "FadeTime" => settings.fade_time = scalar(tag)?,
                _ => {}
            }
        }
        Ok(settings)
    }
}

#[derive(Clone, Debug)]
pub struct FInteriorSettings {
    pub is_world_settings: bool,
    pub exterior_volume: f32,
    pub exterior_time: f32,
    pub exterior_lpf: f32,
    pub exterior_lpf_time: f32,
    pub interior_volume: f32,
    pub interior_time: f32,
    pub interior_lpf: f32,
    pub interior_lpf_time: f32,
}

impl Default for FInteriorSettings {
    /// Initialize UE default ambient zone interior and exterior attenuation settings.
    fn default() -> Self {
        Self {
            is_world_settings: false,
            exterior_volume: 1.0,
            exterior_time: 0.5,
            exterior_lpf: 20000.0,
            exterior_lpf_time: 0.5,
            interior_volume: 1.0,
            interior_time: 0.5,
            interior_lpf: 20000.0,
            interior_lpf_time: 0.5,
        }
    }
}

impl FInteriorSettings {
    /// Read serialized FInteriorSettings fields from an AudioVolume AmbientZoneSettings struct.
    fn read_fields(fields: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let mut settings = Self::default();
        for tag in fields {
            if tag.name == "bIsWorldSettings" {
                settings.is_world_settings = tag.flags & 16 != 0;
                continue;
            }
            let target = match tag.name.as_str() {
                "ExteriorVolume" => &mut settings.exterior_volume,
                "ExteriorTime" => &mut settings.exterior_time,
                "ExteriorLPF" => &mut settings.exterior_lpf,
                "ExteriorLPFTime" => &mut settings.exterior_lpf_time,
                "InteriorVolume" => &mut settings.interior_volume,
                "InteriorTime" => &mut settings.interior_time,
                "InteriorLPF" => &mut settings.interior_lpf,
                "InteriorLPFTime" => &mut settings.interior_lpf_time,
                _ => continue,
            };
            *target = scalar(tag)?;
        }
        Ok(settings)
    }
}

#[derive(Clone, Debug)]
pub struct AAudioVolume {
    pub label: String,
    pub enabled: bool,
    pub priority: f32,
    pub settings: FReverbSettings,
    pub ambient_zone_settings: FInteriorSettings,
    pub guid: [u32; 4],
    pub bounds: Option<FVolumeBounds>,
}

impl Default for AAudioVolume {
    /// Initialize an enabled audio volume matching AAudioVolume defaults.
    fn default() -> Self {
        Self {
            label: String::new(),
            enabled: true,
            priority: 0.0,
            settings: FReverbSettings::default(),
            ambient_zone_settings: FInteriorSettings::default(),
            guid: [0; 4],
            bounds: None,
        }
    }
}

impl AAudioVolume {
    /// Read an AudioVolume actor's priority, reverb, interior settings, and brush bounds.
    pub(crate) fn read(
        bytes: &[u8],
        desc: &FWorldPartitionActorDesc,
        transform: FTransform,
        resolve: &dyn Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<Self, String> {
        let package = FPackage::read(bytes).map_err(|e| format!("AudioVolume package: {e}"))?;
        let tags = crate::AActor::actor_fields(&package, bytes, desc.guid, "AudioVolume")
            .map_err(|e| format!("AudioVolume owner: {e}"))?;
        let mut volume = Self {
            label: desc.label.clone(),
            guid: desc.guid,
            bounds: FVolumeBounds::from_desc(desc, transform),
            ..Self::default()
        };
        for tag in &tags {
            match tag.name.as_str() {
                "Priority" => volume.priority = scalar(tag)?,
                "bEnabled" => volume.enabled = tag.flags & 16 != 0,
                "Settings" => {
                    let fields = FPropertyTag::fields(
                        &mut FArchive::new(tag.data),
                        &package.names,
                        package.summary.property_version(),
                    )
                    .map_err(|e| format!("AudioVolume Settings: {e}"))?;
                    volume.settings = FReverbSettings::read_fields(&package, &fields)?;
                }
                "AmbientZoneSettings" => {
                    let fields = FPropertyTag::fields(
                        &mut FArchive::new(tag.data),
                        &package.names,
                        package.summary.property_version(),
                    )
                    .map_err(|e| format!("AudioVolume AmbientZoneSettings: {e}"))?;
                    volume.ambient_zone_settings = FInteriorSettings::read_fields(&fields)?;
                }
                _ => {}
            }
        }
        volume.resolve_effect(resolve)?;
        Ok(volume)
    }

    /// Resolve any referenced UReverbEffect asset when available on disk.
    pub fn resolve_effect(
        &mut self,
        resolve: &dyn Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<(), String> {
        let Some(path) = self.settings.reverb_effect.as_deref() else {
            return Ok(());
        };
        if let Some(file) = resolve(path)? {
            let bytes = std::fs::read(&file)
                .map_err(|e| format!("Read ReverbEffect {}: {e}", file.display()))?;
            self.settings.resolved_effect = Some(UReverbEffect::read(&bytes)?);
        }
        Ok(())
    }

    /// Check whether an enabled audio volume bounds the specified world position.
    pub fn contains(&self, point: [f32; 3]) -> bool {
        self.enabled
            && self
                .bounds
                .as_ref()
                .is_some_and(|b| b.distance(point) <= 1.0e-3)
    }

    /// Select the highest-priority enabled audio volume containing the given world position.
    pub fn select_at(volumes: &[Self], point: [f32; 3]) -> Option<&Self> {
        volumes
            .iter()
            .filter(|v| v.contains(point))
            .max_by(|a, b| a.priority.total_cmp(&b.priority))
    }
}

/// Decode a finite f32 scalar tag payload.
fn scalar(tag: &FPropertyTag<'_>) -> Result<f32, String> {
    let bytes = tag
        .data
        .try_into()
        .map_err(|_| format!("Invalid float width for {}", tag.name))?;
    let value = f32::from_le_bytes(bytes);
    if !value.is_finite() {
        return Err(format!("Non-finite float in {}", tag.name));
    }
    Ok(value)
}
