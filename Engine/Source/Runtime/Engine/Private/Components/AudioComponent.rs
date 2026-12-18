use crate::sound_attenuation::{FSoundAttenuationSettings, USoundAttenuation};
use core_uobject::{package::FPackage, property::FPropertyTag};
use std::path::PathBuf;
use ue_core::{archive::FArchive, transform::FTransform};

#[derive(Clone, Debug)]
pub struct UAudioComponent {
    pub owner: usize,
    pub component_name: Option<String>,
    pub sound: Option<String>,
    pub override_attenuation: bool,
    pub attenuation_settings: Option<String>,
    pub resolved_attenuation: Option<FSoundAttenuationSettings>,
    pub attenuation_overrides: FSoundAttenuationSettings,
    pub volume_multiplier: f32,
    pub pitch_multiplier: f32,
    pub auto_activate: bool,
    pub relative: FTransform,
    pub world_transform: FTransform,
}

impl Default for UAudioComponent {
    /// Initialize UAudioComponent constructor defaults before applying overrides.
    fn default() -> Self {
        Self {
            owner: 0,
            component_name: None,
            sound: None,
            override_attenuation: false,
            attenuation_settings: None,
            resolved_attenuation: None,
            attenuation_overrides: FSoundAttenuationSettings::default(),
            volume_multiplier: 1.0,
            pitch_multiplier: 1.0,
            auto_activate: true,
            relative: FTransform::identity(),
            world_transform: FTransform::identity(),
        }
    }
}

impl UAudioComponent {
    /// Construct an audio component from serialized property tags in its owning package.
    pub(crate) fn from_package(
        package: &FPackage,
        owner: usize,
        world_transform: FTransform,
        relative: FTransform,
        fields: &[FPropertyTag<'_>],
        component_name: Option<String>,
    ) -> Result<Self, String> {
        let mut component = Self {
            owner,
            component_name,
            relative,
            world_transform,
            ..Self::default()
        };
        component.apply_fields(package, fields)?;
        Ok(component)
    }

    /// Decode serialized UAudioComponent properties into this component.
    pub fn apply_fields(
        &mut self,
        package: &FPackage,
        fields: &[FPropertyTag<'_>],
    ) -> Result<(), String> {
        for tag in fields {
            match tag.name.as_str() {
                "Sound" => self.sound = Self::object_package(package, tag)?,
                "AttenuationSettings" => {
                    self.attenuation_settings = Self::object_package(package, tag)?
                }
                "bOverrideAttenuation" => self.override_attenuation = tag.flags & 16 != 0,
                "bAutoActivate" => self.auto_activate = tag.flags & 16 != 0,
                "VolumeMultiplier" => self.volume_multiplier = scalar(tag)?,
                "PitchMultiplier" => self.pitch_multiplier = scalar(tag)?,
                "AttenuationOverrides" => {
                    let inner = FPropertyTag::fields(
                        &mut FArchive::new(tag.data),
                        &package.names,
                        package.summary.property_version(),
                    )
                    .map_err(|e| format!("Audio AttenuationOverrides: {e}"))?;
                    self.attenuation_overrides.apply_fields(package, &inner)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Resolve any referenced SoundAttenuation asset when present on disk.
    pub fn resolve_attenuation(
        &mut self,
        resolve: &dyn Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<(), String> {
        let Some(path) = self.attenuation_settings.as_deref() else {
            return Ok(());
        };
        if let Some(file) = resolve(path)? {
            let bytes = std::fs::read(&file)
                .map_err(|e| format!("Read SoundAttenuation {}: {e}", file.display()))?;
            let asset = USoundAttenuation::read(&bytes)?;
            self.resolved_attenuation = Some(asset.settings);
        }
        Ok(())
    }

    /// Select overrides when enabled, otherwise the referenced SoundAttenuation asset settings.
    pub fn effective_attenuation(&self) -> Option<&FSoundAttenuationSettings> {
        if self.override_attenuation {
            Some(&self.attenuation_overrides)
        } else {
            self.resolved_attenuation.as_ref()
        }
    }

    /// Evaluate attenuated gain and air-absorption LPF frequency at a listener position.
    pub fn evaluate_at(&self, listener: [f64; 3], distance_scale: f32) -> (f32, f32) {
        let Some(settings) = self.effective_attenuation() else {
            return (self.volume_multiplier, 20000.0);
        };
        let gain = self.volume_multiplier
            * settings.evaluate(self.world_transform, listener, distance_scale);
        let d = settings.distance(self.world_transform, listener);
        (gain, settings.air_absorption_lowpass(d))
    }

    /// Resolve an object tag's imported package path while permitting null references.
    fn object_package(
        package: &FPackage,
        tag: &FPropertyTag<'_>,
    ) -> Result<Option<String>, String> {
        let index = tag
            .object_index()
            .map_err(|e| format!("Read {}: {e}", tag.name))?;
        if index == 0 {
            return Ok(None);
        }
        package
            .imported_package(index)
            .map_err(|e| format!("Resolve {}: {e}", tag.name))
            .map(|p| p.map(str::to_owned))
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
