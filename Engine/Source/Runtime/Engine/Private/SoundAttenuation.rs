use core_uobject::{package::FPackage, property::FPropertyTag};
use curves::curve_float::UCurveFloat;
use signal_processing::dsp;
use ue_core::{archive::FArchive, transform::FTransform};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EAttenuationDistanceModel {
    #[default]
    Linear,
    Logarithmic,
    Inverse,
    LogReverse,
    NaturalSound,
    Custom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EAttenuationShape {
    #[default]
    Sphere,
    Capsule,
    Box,
    Cone,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENaturalSoundFalloffMode {
    #[default]
    Continues,
    Silent,
    Hold,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EAirAbsorptionMethod {
    #[default]
    Linear,
    CustomCurve,
}

#[derive(Clone, Debug)]
pub struct FSoundAttenuationSettings {
    pub distance_algorithm: EAttenuationDistanceModel,
    pub attenuation_shape: EAttenuationShape,
    pub falloff_mode: ENaturalSoundFalloffMode,
    pub db_attenuation_at_max: f32,
    pub attenuation_shape_extents: [f64; 3],
    pub cone_offset: f32,
    pub falloff_distance: f32,
    pub cone_sphere_radius: f32,
    pub cone_sphere_falloff_distance: f32,
    pub custom_attenuation_curve: Option<UCurveFloat>,
    pub attenuate: bool,
    pub spatialize: bool,
    pub attenuate_with_lpf: bool,
    pub enable_log_frequency_scaling: bool,
    pub absorption_method: EAirAbsorptionMethod,
    pub lpf_radius_min: f32,
    pub lpf_radius_max: f32,
    pub lpf_frequency_at_min: f32,
    pub lpf_frequency_at_max: f32,
    pub hpf_frequency_at_min: f32,
    pub hpf_frequency_at_max: f32,
    pub custom_lowpass_air_absorption_curve: Option<UCurveFloat>,
    pub custom_highpass_air_absorption_curve: Option<UCurveFloat>,
}

impl Default for FSoundAttenuationSettings {
    /// Initialize UE default attenuation bounds and air absorption settings.
    fn default() -> Self {
        Self {
            distance_algorithm: EAttenuationDistanceModel::Linear,
            attenuation_shape: EAttenuationShape::Sphere,
            falloff_mode: ENaturalSoundFalloffMode::Continues,
            db_attenuation_at_max: -60.0,
            attenuation_shape_extents: [400.0, 0.0, 0.0],
            cone_offset: 0.0,
            falloff_distance: 3600.0,
            cone_sphere_radius: 0.0,
            cone_sphere_falloff_distance: 0.0,
            custom_attenuation_curve: None,
            attenuate: true,
            spatialize: true,
            attenuate_with_lpf: false,
            enable_log_frequency_scaling: false,
            absorption_method: EAirAbsorptionMethod::Linear,
            lpf_radius_min: 3000.0,
            lpf_radius_max: 6000.0,
            lpf_frequency_at_min: 20000.0,
            lpf_frequency_at_max: 20000.0,
            hpf_frequency_at_min: 0.0,
            hpf_frequency_at_max: 0.0,
            custom_lowpass_air_absorption_curve: None,
            custom_highpass_air_absorption_curve: None,
        }
    }
}

pub struct USoundAttenuation {
    pub settings: FSoundAttenuationSettings,
}

impl USoundAttenuation {
    /// Read a SoundAttenuation asset from a serialized package.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let pkg = FPackage::read(bytes).map_err(|e| format!("Read SoundAttenuation: {e}"))?;
        let asset = pkg
            .exports
            .iter()
            .find(|e| e.asset && pkg.object(e.class) == Ok("SoundAttenuation"))
            .ok_or("Missing SoundAttenuation export")?;
        let tags = FPropertyTag::read(bytes, &pkg, asset)
            .map_err(|e| format!("Read SoundAttenuation tags: {e}"))?;
        let mut settings = FSoundAttenuationSettings::default();
        if let Some(tag) = tags.iter().find(|t| t.name == "Attenuation") {
            let fields = FPropertyTag::fields(
                &mut FArchive::new(tag.data),
                &pkg.names,
                pkg.summary.property_version(),
            )
            .map_err(|e| format!("Read Attenuation struct: {e}"))?;
            settings.apply_fields(&pkg, &fields)?;
        }
        Ok(Self { settings })
    }
}

impl FSoundAttenuationSettings {
    /// Decode serialized FSoundAttenuationSettings property tags over current defaults.
    pub fn apply_fields(
        &mut self,
        package: &FPackage,
        fields: &[FPropertyTag<'_>],
    ) -> Result<(), String> {
        for tag in fields {
            match tag.name.as_str() {
                "DistanceAlgorithm" => {
                    self.distance_algorithm = Self::distance_model(package, tag)?
                }
                "AttenuationShape" => self.attenuation_shape = Self::shape_enum(package, tag)?,
                "FalloffMode" => self.falloff_mode = Self::falloff_enum(package, tag)?,
                "AbsorptionMethod" => self.absorption_method = Self::absorption_enum(package, tag)?,
                "AttenuationShapeExtents" => self.attenuation_shape_extents = Self::vector3(tag)?,
                "CustomAttenuationCurve" => {
                    self.custom_attenuation_curve =
                        UCurveFloat::from_runtime_tag(package, "CustomAttenuationCurve", tag)?;
                }
                "CustomLowpassAirAbsorptionCurve" => {
                    self.custom_lowpass_air_absorption_curve =
                        UCurveFloat::from_runtime_tag(package, "CustomLowpassCurve", tag)?;
                }
                "CustomHighpassAirAbsorptionCurve" => {
                    self.custom_highpass_air_absorption_curve =
                        UCurveFloat::from_runtime_tag(package, "CustomHighpassCurve", tag)?;
                }
                _ => self.apply_scalar_or_flag(tag)?,
            }
        }
        Ok(())
    }

    /// Decode scalar float and boolean overrides onto these attenuation settings.
    fn apply_scalar_or_flag(&mut self, tag: &FPropertyTag<'_>) -> Result<(), String> {
        if tag.types.first().is_some_and(|t| t == "BoolProperty") {
            let value = tag.flags & 16 != 0;
            match tag.name.as_str() {
                "bAttenuate" => self.attenuate = value,
                "bSpatialize" => self.spatialize = value,
                "bAttenuateWithLPF" => self.attenuate_with_lpf = value,
                "bEnableLogFrequencyScaling" => self.enable_log_frequency_scaling = value,
                _ => {}
            }
            return Ok(());
        }
        let target = match tag.name.as_str() {
            "dBAttenuationAtMax" => &mut self.db_attenuation_at_max,
            "ConeOffset" => &mut self.cone_offset,
            "FalloffDistance" => &mut self.falloff_distance,
            "ConeSphereRadius" => &mut self.cone_sphere_radius,
            "ConeSphereFalloffDistance" => &mut self.cone_sphere_falloff_distance,
            "LPFRadiusMin" => &mut self.lpf_radius_min,
            "LPFRadiusMax" => &mut self.lpf_radius_max,
            "LPFFrequencyAtMin" => &mut self.lpf_frequency_at_min,
            "LPFFrequencyAtMax" => &mut self.lpf_frequency_at_max,
            "HPFFrequencyAtMin" => &mut self.hpf_frequency_at_min,
            "HPFFrequencyAtMax" => &mut self.hpf_frequency_at_max,
            _ => return Ok(()),
        };
        *target = Self::scalar(tag)?;
        Ok(())
    }

    /// Evaluate normalized volume gain `[0.0, 1.0]` for a listener world position.
    pub fn evaluate(&self, origin: FTransform, listener: [f64; 3], distance_scale: f32) -> f32 {
        if !self.attenuate {
            return 1.0;
        }
        match self.attenuation_shape {
            EAttenuationShape::Sphere => {
                let d = (Self::dist(origin.translation, listener)
                    - self.attenuation_shape_extents[0])
                    .max(0.0) as f32;
                self.attenuation_eval(d, self.falloff_distance, distance_scale)
            }
            EAttenuationShape::Box => self.eval_box(origin, listener, distance_scale),
            EAttenuationShape::Capsule => self.eval_capsule(origin, listener, distance_scale),
            EAttenuationShape::Cone => self.eval_cone(origin, listener, distance_scale),
        }
    }

    /// Measure shape surface distance used for air absorption and reverb sends.
    pub fn distance(&self, origin: FTransform, listener: [f64; 3]) -> f32 {
        match self.attenuation_shape {
            EAttenuationShape::Sphere => (Self::dist(origin.translation, listener)
                - self.attenuation_shape_extents[0])
                .max(0.0) as f32,
            EAttenuationShape::Box => self.box_distance_sq(origin, listener).sqrt() as f32,
            EAttenuationShape::Capsule => self.capsule_distance(origin, listener),
            EAttenuationShape::Cone => {
                let forward = origin.rotation.rotate([1.0, 0.0, 0.0]);
                let cone_origin = std::array::from_fn(|i| {
                    origin.translation[i] - forward[i] * f64::from(self.cone_offset)
                });
                (Self::dist(cone_origin, listener) - self.attenuation_shape_extents[0]).max(0.0)
                    as f32
            }
        }
    }

    /// Compute the 1D attenuation curve multiplier for an unscaled surface distance.
    pub fn attenuation_eval(&self, distance: f32, falloff: f32, distance_scale: f32) -> f32 {
        let falloff_copy = falloff.max(1.0);
        let mut d = distance * distance_scale;
        let result = match self.distance_algorithm {
            EAttenuationDistanceModel::Linear => 1.0 - (d / falloff_copy),
            EAttenuationDistanceModel::Logarithmic => {
                d = d.max(1.0e-4);
                0.5 * -(d / falloff_copy).ln()
            }
            EAttenuationDistanceModel::Inverse => {
                d = d.max(1.0e-4);
                0.02 / (d / falloff_copy)
            }
            EAttenuationDistanceModel::LogReverse => {
                if d > falloff_copy {
                    0.0
                } else {
                    let arg = (1.0 - (d / falloff_copy)).max(1.0e-4);
                    1.0 + 0.5 * arg.ln()
                }
            }
            EAttenuationDistanceModel::NaturalSound => self.eval_natural_sound(d, falloff_copy),
            EAttenuationDistanceModel::Custom => self
                .custom_attenuation_curve
                .as_ref()
                .map_or(1.0, |c| c.eval(d / falloff_copy)),
        };
        result.clamp(0.0, 1.0)
    }

    /// Evaluate the NaturalSound decibel curve with Continues, Silent, or Hold bounds.
    fn eval_natural_sound(&self, distance: f32, falloff: f32) -> f32 {
        let max_db = self.db_attenuation_at_max.min(0.0);
        let raw_alpha = distance / falloff;
        match self.falloff_mode {
            ENaturalSoundFalloffMode::Hold => {
                dsp::convert_to_linear(raw_alpha.clamp(0.0, 1.0) * max_db)
            }
            ENaturalSoundFalloffMode::Silent => {
                let alpha = raw_alpha.clamp(0.0, 1.0);
                if alpha < 1.0 {
                    dsp::convert_to_linear(alpha * max_db)
                } else {
                    0.0
                }
            }
            ENaturalSoundFalloffMode::Continues => dsp::convert_to_linear(raw_alpha * max_db),
        }
    }

    /// Evaluate air-absorption lowpass cutoff frequency in Hz for a surface distance.
    pub fn air_absorption_lowpass(&self, distance: f32) -> f32 {
        if !self.attenuate_with_lpf {
            return 20000.0;
        }
        self.eval_frequency(
            distance,
            [self.lpf_frequency_at_min, self.lpf_frequency_at_max],
            self.custom_lowpass_air_absorption_curve.as_ref(),
        )
    }

    /// Evaluate air-absorption highpass cutoff frequency in Hz for a surface distance.
    pub fn air_absorption_highpass(&self, distance: f32) -> f32 {
        if !self.attenuate_with_lpf {
            return 0.0;
        }
        self.eval_frequency(
            distance,
            [self.hpf_frequency_at_min, self.hpf_frequency_at_max],
            self.custom_highpass_air_absorption_curve.as_ref(),
        )
    }

    /// Map attenuation distance across linear or logarithmic absorption frequency ranges.
    fn eval_frequency(&self, distance: f32, range: [f32; 2], curve: Option<&UCurveFloat>) -> f32 {
        if (range[0] - range[1]).abs() <= f32::EPSILON {
            return range[0];
        }
        if (self.lpf_radius_min - self.lpf_radius_max).abs() <= 1.0e-5 {
            return if distance > self.lpf_radius_min {
                range[1]
            } else {
                range[0]
            };
        }
        let domain = [
            f64::from(self.lpf_radius_min),
            f64::from(self.lpf_radius_max),
        ];
        if self.absorption_method == EAirAbsorptionMethod::Linear {
            if self.enable_log_frequency_scaling {
                return dsp::get_log_frequency_clamped(
                    distance,
                    domain,
                    [f64::from(range[0]), f64::from(range[1])],
                );
            }
            let alpha = ((distance - self.lpf_radius_min)
                / (self.lpf_radius_max - self.lpf_radius_min))
                .clamp(0.0, 1.0);
            return range[0] + (range[1] - range[0]) * alpha;
        }
        let alpha = ((distance - self.lpf_radius_min)
            / (self.lpf_radius_max - self.lpf_radius_min))
            .clamp(0.0, 1.0);
        let mapped = curve.map_or(alpha, |c| c.eval(alpha).clamp(0.0, 1.0));
        let ordered = [
            f64::from(range[0].min(range[1])),
            f64::from(range[0].max(range[1])),
        ];
        if self.enable_log_frequency_scaling {
            dsp::get_log_frequency_clamped(mapped, [0.0, 1.0], ordered)
        } else {
            ordered[0] as f32 + (ordered[1] - ordered[0]) as f32 * mapped
        }
    }

    /// Evaluate box-shaped attenuation without component scale distortion.
    fn eval_box(&self, origin: FTransform, listener: [f64; 3], distance_scale: f32) -> f32 {
        let dist_sq = self.box_distance_sq(origin, listener);
        let falloff = f64::from(self.falloff_distance);
        if dist_sq <= 1.0e-8 || dist_sq < falloff * falloff {
            self.attenuation_eval(dist_sq.sqrt() as f32, self.falloff_distance, distance_scale)
        } else {
            0.0
        }
    }

    /// Measure squared distance from the listener to the unscaled oriented box extents.
    fn box_distance_sq(&self, origin: FTransform, listener: [f64; 3]) -> f64 {
        let delta = std::array::from_fn(|i| listener[i] - origin.translation[i]);
        let local = origin.rotation.inverse().rotate(delta);
        local
            .into_iter()
            .zip(self.attenuation_shape_extents)
            .map(|(p, e)| {
                let d = (p.abs() - e.abs()).max(0.0);
                d * d
            })
            .sum()
    }

    /// Evaluate capsule-shaped attenuation along local Z.
    fn eval_capsule(&self, origin: FTransform, listener: [f64; 3], distance_scale: f32) -> f32 {
        let d = self.capsule_distance(origin, listener);
        self.attenuation_eval(d, self.falloff_distance, distance_scale)
    }

    /// Measure signed-clamped distance outside the oriented capsule.
    fn capsule_distance(&self, origin: FTransform, listener: [f64; 3]) -> f32 {
        let half_height = self.attenuation_shape_extents[0];
        let radius = self.attenuation_shape_extents[1];
        if half_height <= radius {
            return (Self::dist(origin.translation, listener) - radius).max(0.0) as f32;
        }
        let axis_z = origin.rotation.rotate([0.0, 0.0, 1.0]);
        let offset = half_height - radius;
        let a = std::array::from_fn(|i| origin.translation[i] - axis_z[i] * offset);
        let b = std::array::from_fn(|i| origin.translation[i] + axis_z[i] * offset);
        (Self::point_segment_dist(listener, a, b) - radius).max(0.0) as f32
    }

    /// Evaluate directional cone attenuation with optional rear sphere radius.
    fn eval_cone(&self, origin: FTransform, listener: [f64; 3], distance_scale: f32) -> f32 {
        let forward = origin.rotation.rotate([1.0, 0.0, 0.0]);
        let cone_origin = std::array::from_fn(|i| {
            origin.translation[i] - forward[i] * f64::from(self.cone_offset)
        });
        let mut sphere_att = 0.0f32;
        if self.cone_sphere_radius > 1.0e-5 {
            let sd = (Self::dist(cone_origin, listener) - f64::from(self.cone_sphere_radius))
                .max(0.0) as f32;
            sphere_att =
                self.attenuation_eval(sd, self.cone_sphere_falloff_distance, distance_scale);
        }
        if f64::from(self.cone_sphere_radius) >= self.attenuation_shape_extents[0] {
            return sphere_att;
        }
        let dist =
            (Self::dist(cone_origin, listener) - self.attenuation_shape_extents[0]).max(0.0) as f32;
        let mut att = self.attenuation_eval(dist, self.falloff_distance, distance_scale);
        if att > 0.0 {
            let delta = Self::sub(listener, cone_origin);
            let len_sq: f64 = delta.iter().map(|v| v * v).sum();
            let theta = if len_sq > 1.0e-12 {
                let inv = len_sq.sqrt().recip();
                let dot: f64 = forward.iter().zip(delta).map(|(f, d)| f * d * inv).sum();
                dot.clamp(-1.0, 1.0).acos().abs().to_degrees() as f32
            } else {
                0.0
            };
            att *= self.attenuation_eval(
                theta - self.attenuation_shape_extents[1] as f32,
                self.attenuation_shape_extents[2] as f32,
                1.0,
            );
        }
        att.max(sphere_att)
    }

    /// Subtract two 3D vectors componentwise.
    fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }

    /// Measure Euclidean distance between two double-precision positions.
    fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
        let d = Self::sub(b, a);
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    }

    /// Measure Euclidean distance from a point to a finite line segment.
    fn point_segment_dist(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
        let ab = Self::sub(b, a);
        let ap = Self::sub(p, a);
        let ab_len_sq: f64 = ab.iter().map(|v| v * v).sum();
        if ab_len_sq <= 1.0e-12 {
            return Self::dist(p, a);
        }
        let t = (ab.iter().zip(ap).map(|(u, v)| u * v).sum::<f64>() / ab_len_sq).clamp(0.0, 1.0);
        let closest = std::array::from_fn(|i| a[i] + ab[i] * t);
        Self::dist(p, closest)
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

    /// Decode either a 12-byte legacy FVector3f or 24-byte LWC FVector3d payload.
    fn vector3(tag: &FPropertyTag<'_>) -> Result<[f64; 3], String> {
        if tag.data.len() == 24 {
            let v = FArchive::new(tag.data)
                .doubles::<3>()
                .map_err(|e| format!("Read vec64 {}: {e}", tag.name))?;
            if !v.iter().all(|c| c.is_finite()) {
                return Err(format!("Non-finite vec64 in {}", tag.name));
            }
            return Ok(v);
        }
        if tag.data.len() == 12 {
            let mut v = [0.0; 3];
            for (dst, chunk) in v.iter_mut().zip(tag.data.as_chunks::<4>().0) {
                *dst = f64::from(f32::from_le_bytes(*chunk));
            }
            if !v.iter().all(|c| c.is_finite()) {
                return Err(format!("Non-finite vec32 in {}", tag.name));
            }
            return Ok(v);
        }
        Err(format!(
            "Invalid vector size {} in {}",
            tag.data.len(),
            tag.name
        ))
    }

    /// Resolve a ByteProperty or EnumProperty variant tail name or byte index.
    fn enum_variant(package: &FPackage, tag: &FPropertyTag<'_>) -> Result<String, String> {
        if tag.data.len() == 1 {
            return Ok(tag.data[0].to_string());
        }
        package
            .names
            .resolve(&mut FArchive::new(tag.data))
            .map_err(|e| format!("Resolve enum {}: {e}", tag.name))
    }

    /// Decode EAttenuationDistanceModel.
    fn distance_model(
        package: &FPackage,
        tag: &FPropertyTag<'_>,
    ) -> Result<EAttenuationDistanceModel, String> {
        let raw = Self::enum_variant(package, tag)?;
        Ok(match raw.rsplit("::").next().unwrap_or(&raw) {
            "Linear" | "0" => EAttenuationDistanceModel::Linear,
            "Logarithmic" | "1" => EAttenuationDistanceModel::Logarithmic,
            "Inverse" | "2" => EAttenuationDistanceModel::Inverse,
            "LogReverse" | "3" => EAttenuationDistanceModel::LogReverse,
            "NaturalSound" | "4" => EAttenuationDistanceModel::NaturalSound,
            "Custom" | "5" => EAttenuationDistanceModel::Custom,
            other => return Err(format!("Unknown distance algorithm {other}")),
        })
    }

    /// Decode EAttenuationShape.
    fn shape_enum(package: &FPackage, tag: &FPropertyTag<'_>) -> Result<EAttenuationShape, String> {
        let raw = Self::enum_variant(package, tag)?;
        Ok(match raw.rsplit("::").next().unwrap_or(&raw) {
            "Sphere" | "0" => EAttenuationShape::Sphere,
            "Capsule" | "1" => EAttenuationShape::Capsule,
            "Box" | "2" => EAttenuationShape::Box,
            "Cone" | "3" => EAttenuationShape::Cone,
            other => return Err(format!("Unknown attenuation shape {other}")),
        })
    }

    /// Decode ENaturalSoundFalloffMode.
    fn falloff_enum(
        package: &FPackage,
        tag: &FPropertyTag<'_>,
    ) -> Result<ENaturalSoundFalloffMode, String> {
        let raw = Self::enum_variant(package, tag)?;
        Ok(match raw.rsplit("::").next().unwrap_or(&raw) {
            "Continues" | "0" => ENaturalSoundFalloffMode::Continues,
            "Silent" | "1" => ENaturalSoundFalloffMode::Silent,
            "Hold" | "2" => ENaturalSoundFalloffMode::Hold,
            other => return Err(format!("Unknown natural falloff mode {other}")),
        })
    }

    /// Decode EAirAbsorptionMethod.
    fn absorption_enum(
        package: &FPackage,
        tag: &FPropertyTag<'_>,
    ) -> Result<EAirAbsorptionMethod, String> {
        let raw = Self::enum_variant(package, tag)?;
        Ok(match raw.rsplit("::").next().unwrap_or(&raw) {
            "Linear" | "0" => EAirAbsorptionMethod::Linear,
            "CustomCurve" | "1" => EAirAbsorptionMethod::CustomCurve,
            other => return Err(format!("Unknown air absorption method {other}")),
        })
    }
}
