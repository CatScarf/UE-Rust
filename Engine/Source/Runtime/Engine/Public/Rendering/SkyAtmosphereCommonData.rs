use crate::sky_atmosphere::{
    ESkyAtmosphereTransformMode, FTentDistribution, USkyAtmosphereComponent,
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FAtmosphereSetup {
    pub planet_center_km: [f64; 3],
    pub bottom_radius_km: f32,
    pub top_radius_km: f32,
    pub mie_extinction: [f32; 3],
    pub mie_density_exp_scale: f32,
    pub rayleigh_density_exp_scale: f32,
    pub absorption_density_0_layer_width: f32,
    pub absorption_density_linear_term: [f32; 2],
    pub absorption_density_constant_term: [f32; 2],
}

impl FAtmosphereSetup {
    pub const CM_TO_SKY_UNIT: f32 = 1.0e-5;
    pub const SKY_UNIT_TO_CM: f32 = 100_000.;

    /// Convert the component's optical lengths and its world-space transform to sky units.
    pub fn new(component: &USkyAtmosphereComponent, translation: [f64; 3]) -> Self {
        let mut setup = Self {
            bottom_radius_km: component.bottom_radius,
            top_radius_km: component.bottom_radius + component.atmosphere_height,
            mie_extinction: std::array::from_fn(|i| component.mie[i] + component.absorption[i]),
            mie_density_exp_scale: -1. / component.mie_height,
            rayleigh_density_exp_scale: -1. / component.rayleigh_height,
            ..Self::default()
        };
        setup.update_transform(translation, component.transform_mode);
        setup.set_absorption_distribution(component.other_tent_distribution);
        setup
    }

    /// Position the sphere relative to the absolute origin or to the component pivot.
    pub fn update_transform(&mut self, translation: [f64; 3], mode: ESkyAtmosphereTransformMode) {
        let mut center = match mode {
            ESkyAtmosphereTransformMode::PlanetTopAtAbsoluteWorldOrigin => [0.; 3],
            _ => translation.map(|v| v * f64::from(Self::CM_TO_SKY_UNIT)),
        };
        if mode != ESkyAtmosphereTransformMode::PlanetCenterAtComponentTransform {
            center[2] -= f64::from(self.bottom_radius_km);
        }
        self.planet_center_km = center;
    }

    /// Resolve the two linear absorption profiles on either side of the tip.
    fn set_absorption_distribution(&mut self, tent: FTentDistribution) {
        if tent.width > 0. && tent.tip_value > 0. {
            let slope = tent.tip_value / tent.width;
            self.absorption_density_0_layer_width = tent.tip_altitude;
            self.absorption_density_linear_term = [slope, -slope];
            self.absorption_density_constant_term = self
                .absorption_density_linear_term
                .map(|m| tent.tip_value - tent.tip_altitude * m);
        }
    }

    /// Compute the density at a height above the reference sphere.
    pub fn absorption_density(&self, height: f32) -> f32 {
        let i = usize::from(height >= self.absorption_density_0_layer_width);
        (self.absorption_density_linear_term[i] * height + self.absorption_density_constant_term[i])
            .clamp(0., 1.)
    }

    /// Build a stable local frame for horizon-sensitive sky lookups.
    pub fn sky_view_lut_referential(position: [f32; 3], forward: [f32; 3]) -> [[f32; 3]; 3] {
        let normalize = |v: [f32; 3]| {
            let length_squared = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
            if length_squared < 1.0e-8 {
                return v;
            }
            let scale = length_squared.sqrt().recip();
            v.map(|x| x * scale)
        };
        let cross = |a: [f32; 3], b: [f32; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let up = normalize(position);
        let dot = up[0] * forward[0] + up[1] * forward[1] + up[2] * forward[2];
        if dot.abs() > 0.999 {
            let [x, y, z] = up;
            let sign = if z >= 0. { 1. } else { -1. };
            let a = -1. / (sign + z);
            let b = x * y * a;
            [
                [1. + sign * a * (x * x), sign * b, -sign * x],
                [b, sign + a * (y * y), -y],
                up,
            ]
        } else {
            let left = normalize(cross(forward, up));
            [normalize(cross(up, left)), left, up]
        }
    }

    /// Keep the sky observer above the ground while preserving its radial direction.
    pub fn sky_camera_position(&self, origin: [f64; 3]) -> [f32; 3] {
        let center = self
            .planet_center_km
            .map(|v| v * f64::from(Self::SKY_UNIT_TO_CM));
        let relative: [f64; 3] = std::array::from_fn(|i| origin[i] - center[i]);
        let distance = relative.iter().map(|v| v * v).sum::<f64>().sqrt() as f32;
        let minimum = self.bottom_radius_km * Self::SKY_UNIT_TO_CM + 0.005 * Self::SKY_UNIT_TO_CM;
        let translated = if distance >= minimum {
            [0.; 3]
        } else if distance > 0. {
            relative.map(|v| (f64::from(minimum) * (v / f64::from(distance)) - v) as f32)
        } else {
            [0., 0., minimum]
        };
        std::array::from_fn(|i| (translated[i] - (-relative[i]) as f32) * Self::CM_TO_SKY_UNIT)
    }
}
