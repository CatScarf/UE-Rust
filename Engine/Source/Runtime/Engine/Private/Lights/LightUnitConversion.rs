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
    /// Convert an authored intensity to the centimeter-based scene brightness before IES modulation.
    pub fn compute_light_brightness(&self) -> f32 {
        if !self.inverse_squared {
            return self.intensity;
        }
        match self.units {
            ELightUnits::Unitless => 16. * self.intensity,
            ELightUnits::Candelas => 10000. * self.intensity,
            ELightUnits::EV => 10000. * self.intensity.exp2(),
            ELightUnits::Nits => {
                self.intensity
                    * 4.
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
                self.intensity * 10000. / solid_angle
            }
        }
    }
}
