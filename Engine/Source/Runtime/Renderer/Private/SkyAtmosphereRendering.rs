use render_core::FShaderParameters;
use ue_engine::sky_light::{FSHVectorRGB3, USkyLightComponent};
use ue_engine::{
    directional_light::UDirectionalLightComponent, sky_atmosphere::USkyAtmosphereComponent,
};

pub(super) struct FSkyAtmosphereSceneProxy<'a> {
    pub sky: &'a USkyAtmosphereComponent,
    pub sun: &'a UDirectionalLightComponent,
}

impl FSkyAtmosphereSceneProxy<'_> {
    pub const SAMPLES: usize = 64;

    /// Compute the forward path to space or the first planet intersection.
    fn distance(&self, h: f32, mu: f32) -> (f32, bool) {
        let r = self.sky.bottom_radius;
        let t = (r + h) * mu;
        let ground = t * t - h * (2. * r + h);
        if t < 0. && ground >= 0. {
            return (-t - ground.sqrt(), true);
        }
        let top = self.sky.atmosphere_height;
        ((t * t + (top - h) * (2. * r + top + h)).sqrt() - t, false)
    }

    /// Sample a spherical air column at a distance along a straight ray.
    fn altitude(&self, h: f32, mu: f32, d: f32) -> f32 {
        let radius = self.sky.bottom_radius + h;
        let delta = d * (d + 2. * radius * mu);
        (h + delta / ((radius * radius + delta).sqrt() + radius)).max(0.)
    }

    /// Evaluate molecular, aerosol and ozone concentrations at a point.
    fn medium(&self, h: f32) -> ([f32; 3], f32, f32) {
        let s = self.sky;
        let r = (-h / s.rayleigh_height).exp();
        let m = (-h / s.mie_height).exp();
        let o = (1. - (h - 25.).abs() / 15.).max(0.);
        (
            std::array::from_fn(|i| {
                s.rayleigh[i] * r + (s.mie[i] + s.absorption[i]) * m + s.ozone[i] * o
            }),
            r,
            m,
        )
    }

    /// Integrate direct sunlight along the local solar zenith.
    pub fn transmission(&self, h: f32) -> [f32; 3] {
        let mu = self.sun.direction[2];
        let (length, blocked) = self.distance(h, mu);
        if blocked {
            return [0.; 3];
        }
        let mut depth = [0.; 3];
        for i in 0..8 {
            let a = i as f32 / 8.;
            let b = (i + 1) as f32 / 8.;
            let d = length * (a * a + b * b) * 0.5;
            let (ext, _, _) = self.medium(self.altitude(h, mu, d));
            for j in 0..3 {
                depth[j] += length * (b * b - a * a) * ext[j];
            }
        }
        depth.map(|v| (-v).exp())
    }

    /// Separate the view integral from the angle-dependent phase functions.
    fn sample(&self, h: f32, mu: f32, energy: [f32; 3]) -> ([f32; 3], [f32; 3]) {
        let (length, _) = self.distance(h, mu);
        let mut r = [0.; 3];
        let mut m = [0.; 3];
        let mut weight = energy;
        for i in 0..24 {
            let a = i as f32 / 24.;
            let b = (i + 1) as f32 / 24.;
            let ds = length * (b * b - a * a);
            let height = self.altitude(h, mu, length * (a * a + b * b) * 0.5);
            let (ext, air, dust) = self.medium(height);
            let sun = self.transmission(height);
            for j in 0..3 {
                let attenuation = (-ext[j] * ds).exp();
                let path = if ext[j] * ds < 0.0001 {
                    ds
                } else {
                    (1. - attenuation) / ext[j]
                };
                let incident = weight[j] * sun[j] * path;
                r[j] += incident * self.sky.rayleigh[j] * air;
                m[j] += incident * self.sky.mie[j] * dust;
                weight[j] *= attenuation;
            }
        }
        (r, m)
    }

    /// Integrate the diffuse sky at the capture origin, excluding the direct solar disk.
    pub fn capture(&self, light: &USkyLightComponent, z: f32) -> FSHVectorRGB3 {
        let mut result = FSHVectorRGB3::default();
        let h = (z * 0.00001).clamp(0., self.sky.atmosphere_height);
        let energy = self.sun.irradiance();
        let energy = std::array::from_fn(|j| energy[j] * self.sky.luminance[j]);
        let [sx, sy, sz] = self.sun.direction;
        let g = self.sky.anisotropy;
        let pi = std::f32::consts::PI;
        for i in 0..32 {
            let mu = (i as f32 + 0.5) / 16. - 1.;
            let horizontal = (1. - mu * mu).sqrt();
            let (r, m) = self.sample(h, mu, energy);
            for j in 0..32 {
                let (sin, cos) = ((j as f32 + 0.5) * pi / 16.).sin_cos();
                let x = horizontal * cos;
                let y = horizontal * sin;
                let c = sx * x + sy * y + sz * mu;
                let rayleigh = 3. * (1. + c * c) / (16. * pi);
                let mie = (1. - g * g) / (4. * pi * (1. + g * g - 2. * g * c).max(1e-6).powf(1.5));
                let sky = std::array::from_fn(|k| r[k] * rayleigh + m[k] * mie);
                result.add_diffuse([x, y, mu], light.radiance(mu, sky), pi / 256.);
            }
        }
        result
    }

    /// Upload the solar disk and paired view samples with denser spacing near the horizon.
    pub fn upload(&self, data: &mut FShaderParameters, z: f32, terms: u8) -> [f32; 3] {
        let mut ambient = [0.; 3];
        let h = (z * 0.00001).clamp(0., self.sky.atmosphere_height);
        let irradiance = self.sun.irradiance();
        let energy = std::array::from_fn(|j| irradiance[j] * self.sky.luminance[j]);
        let edge = (self.sun.source_angle.clamp(0., 180.).to_radians() * 0.5).cos();
        let trans = self.transmission(h);
        let area = std::f32::consts::PI * (1. - edge * edge);
        data.push(self.sun.direction, edge);
        data.push(
            std::array::from_fn(|j| {
                if terms & 2 != 0 && area > 0. {
                    energy[j] * trans[j] / area
                } else {
                    0.
                }
            }),
            self.sky.anisotropy,
        );
        for i in 0..Self::SAMPLES {
            let u = 2. * i as f32 / (Self::SAMPLES - 1) as f32 - 1.;
            let (r, m) = self.sample(h, u * u.abs(), energy);
            if u > 0. {
                let mu = u * u;
                let sun = self.sun.direction[2];
                let g = self.sky.anisotropy;
                let width = ((1. - sun * sun) * (1. - mu * mu)).max(0.).sqrt();
                let weight = (mu - ((u - 2. / (Self::SAMPLES - 1) as f32).max(0.)).powi(2)) / 16.;
                for j in 0..16 {
                    let c =
                        mu * sun + width * ((j as f32 + 0.5) * std::f32::consts::TAU / 16.).cos();
                    let rayleigh = 3. * (1. + c * c) / (16. * std::f32::consts::PI);
                    let mie = (1. - g * g)
                        / (4.
                            * std::f32::consts::PI
                            * (1. + g * g - 2. * g * c).max(1e-6).powf(1.5));
                    for k in 0..3 {
                        ambient[k] += weight * (r[k] * rayleigh + m[k] * mie);
                    }
                }
            }
            data.push(if terms & 1 != 0 { r } else { [0.; 3] }, 0.);
            data.push(if terms & 1 != 0 { m } else { [0.; 3] }, 0.);
        }
        ambient
    }
}
