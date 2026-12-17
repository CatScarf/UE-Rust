use crate::local_light::ULocalLightComponent;
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ELightUnits {
    Unitless,
    Candelas,
    Lumens,
    EV,
    Nits,
}

impl ELightUnits {
    /// Resolve the serialized native enum value independently of its package prefix.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "Unitless" => Ok(Self::Unitless),
            "Lumens" => Ok(Self::Lumens),
            "Candelas" => Ok(Self::Candelas),
            "EV" => Ok(Self::EV),
            "Nits" => Ok(Self::Nits),
            _ => Err(format!("Unknown ELightUnits {value}")),
        }
    }

    /// Label the authored intensity in its original photometric units.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Unitless => "",
            Self::Candelas => "cd",
            Self::Lumens => "lm",
            Self::EV => "EV100",
            Self::Nits => "cd/m²",
        }
    }
}

impl ULocalLightComponent {
    /// Apply IES profile brightness overrides and peak multiplier before unit scaling.
    pub fn apply_ies_brightness(&self) -> f32 {
        let mut brightness = self.intensity;
        if self.ies_profile.is_some() {
            let ev_unit = self.units == ELightUnits::EV;
            if ev_unit {
                brightness = brightness.exp2();
            }
            if self.use_ies_brightness
                && let Some(ies_brightness) = self.ies_brightness
            {
                brightness = ies_brightness * self.ies_brightness_scale;
            }
            brightness *= self.ies_multiplier;
            if ev_unit {
                brightness = brightness.log2();
            }
        }
        brightness
    }

    /// Convert an authored intensity to the centimeter-based scene brightness after IES scaling.
    pub fn compute_light_brightness(&self) -> f32 {
        let base = self.apply_ies_brightness();
        if let Some(rect) = self.rect {
            let area = rect.clamped_width() * rect.clamped_height();
            let mut brightness = match self.units {
                ELightUnits::Unitless => 16. * base,
                ELightUnits::Candelas => 10000. * base,
                ELightUnits::Nits => base * area,
                ELightUnits::Lumens => base * (10000. / PI),
                ELightUnits::EV => {
                    let lum = 10000. * base.exp2();
                    if rect.broken_ev_math { base * lum } else { lum }
                }
            };
            if rect.legacy_doubling {
                brightness *= 2.;
            }
            return brightness;
        }
        if !self.inverse_squared {
            return base;
        }
        match self.units {
            ELightUnits::Unitless => 16. * base,
            ELightUnits::Candelas => 10000. * base,
            ELightUnits::EV => 10000. * base.exp2(),
            ELightUnits::Nits => {
                base * 4.
                    * PI
                    * self.source_radius
                    * (self.source_radius + 0.5 * self.source_length)
            }
            ELightUnits::Lumens => {
                let solid_angle = self.cone_angles.map_or(4. * PI, |[inner, outer]| {
                    let lower = inner.clamp(0., 88.9).to_radians() + 0.001;
                    let angle = outer
                        .to_radians()
                        .clamp(lower, 88.9f32.to_radians() + 0.001);
                    2. * PI * (1. - angle.cos())
                });
                base * 10000. / solid_angle
            }
        }
    }
}
