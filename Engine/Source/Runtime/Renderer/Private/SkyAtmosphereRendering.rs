#[path = "SkyAtmosphereLut.rs"]
mod lut;
use lut::FAtmosphereLuts;
use render_core::FShaderParameters;
use ue_engine::sky_light::{FSHVectorRGB3, USkyLightComponent};
use ue_engine::{
    directional_light::UDirectionalLightComponent, sky_atmosphere::USkyAtmosphereComponent,
};

pub struct FSkyAtmosphereSceneProxy<'a> {
    pub sky: &'a USkyAtmosphereComponent,
    pub sun: &'a UDirectionalLightComponent,
}

#[derive(Default)]
pub struct FSkyAtmosphereViewState {
    view: Option<SkyView>,
    capture: Option<(USkyLightComponent, f32, FSHVectorRGB3)>,
}

struct SkyView {
    sky: USkyAtmosphereComponent,
    sun: UDirectionalLightComponent,
    terms: u8,
    origin: [f32; 3],
    basis: [[f32; 3]; 3],
    table: FShaderParameters,
    ambient: [f32; 3],
}

pub struct FSkyAtmosphereLUTs<'a> {
    optical: std::sync::Arc<FAtmosphereLuts>,
    pub table: &'a FShaderParameters,
    pub ambient: [f32; 3],
    pub irradiance: FSHVectorRGB3,
    pub reused_view: bool,
    pub reused_capture: bool,
}

impl FSkyAtmosphereLUTs<'_> {
    /// Retain the actual CPU transfer tables as external inputs to the captured frame.
    pub fn bind(&self, layout: &mut rhi::FRHISceneLayout<'_>) {
        for (name, table) in [
            ("SkyAtmosphere.TransmittanceLut", &self.optical.transmission),
            (
                "SkyAtmosphere.MultiScatteredLuminanceLut",
                &self.optical.multiple,
            ),
        ] {
            layout.external_images.push(rhi::FRHIExternalImage {
                name,
                extent: table.extent,
                texels: table.texels.clone(),
            });
        }
    }
}

impl FSkyAtmosphereViewState {
    /// Reuse view scattering near the original camera and invalidate the sky capture independently.
    pub fn update(
        &mut self,
        proxy: &FSkyAtmosphereSceneProxy<'_>,
        camera: &ue_engine::FSceneView,
        terms: u8,
        light: Option<(&USkyLightComponent, f32)>,
    ) -> FSkyAtmosphereLUTs<'_> {
        let basis = [camera.right, camera.up, camera.forward];
        let same_medium = self.view.as_ref().is_some_and(|old| {
            &old.sky == proxy.sky && &old.sun == proxy.sun && old.terms == terms
        });
        let reused_view = same_medium
            && self.view.as_ref().is_some_and(|old| {
                let distance = old
                    .origin
                    .iter()
                    .zip(camera.origin)
                    .map(|(a, b)| (a - b) * (a - b))
                    .sum::<f32>();
                distance <= 100. * 100.
                    && old
                        .basis
                        .as_flattened()
                        .iter()
                        .zip(basis.as_flattened())
                        .all(|(a, b)| (a - b).abs() <= 1e-3)
            });
        if !reused_view {
            self.view = None;
        }
        let view = self.view.get_or_insert_with(|| {
            let mut table = FShaderParameters::default();
            let ambient = proxy.upload(&mut table, camera.origin[2], terms);
            SkyView {
                sky: proxy.sky.clone(),
                sun: proxy.sun.clone(),
                origin: camera.origin,
                basis,
                terms,
                table,
                ambient,
            }
        });
        let light = light.filter(|_| terms & 1 != 0);
        let reused_capture = same_medium
            && self
                .capture
                .as_ref()
                .is_some_and(|(old, z, _)| light == Some((old, *z)));
        if !reused_capture {
            self.capture = light.map(|(source, z)| (source.clone(), z, proxy.capture(source, z)));
        }
        let irradiance = self
            .capture
            .as_ref()
            .map(|(_, _, sh)| sh.clone())
            .unwrap_or_default();
        FSkyAtmosphereLUTs {
            optical: FAtmosphereLuts::get(proxy),
            table: &view.table,
            ambient: view.ambient,
            irradiance,
            reused_view,
            reused_capture,
        }
    }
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
        FAtmosphereLuts::get(self)
            .transmission
            .to_sun(self, h, self.sun.direction[2])
    }

    /// Integrate single scattering and the isotropic source along one zenith direction.
    fn sample(&self, h: f32, mu: f32, energy: [f32; 3]) -> [[f32; 3]; 3] {
        let tables = FAtmosphereLuts::get(self);
        let (length, _) = self.distance(h, mu);
        let count = 4. + 124. * (length / 150.).min(1.);
        let whole = count.floor();
        let edge = |i: usize| {
            if i > whole as usize {
                length
            } else {
                length * (i * i) as f32 / (whole * count)
            }
        };
        let mut light = [[0.; 3]; 3];
        let mut through = energy;
        let cosine = self.sun.direction[2];
        for i in 0..count.ceil() as usize {
            let start = edge(i);
            let step = edge(i + 1) - start;
            let z = self.altitude(h, mu, start + step * 0.3);
            let (ext, r, m) = self.medium(z);
            let direct = tables.transmission.to_sun(self, z, cosine);
            let scattered = tables.indirect(z, cosine);
            for c in 0..3 {
                let t = (-ext[c] * step).exp();
                let path = through[c] * (1. - t) / ext[c].max(1e-9);
                let rayleigh = self.sky.rayleigh[c] * r;
                let aerosol = self.sky.mie[c] * m;
                light[0][c] += path * direct[c] * rayleigh;
                light[1][c] += path * direct[c] * aerosol;
                light[2][c] += path * scattered[c] * (rayleigh + aerosol);
                through[c] *= t;
            }
        }
        light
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
            let [r, m, multiple] = self.sample(h, mu, energy);
            for j in 0..32 {
                let (sin, cos) = ((j as f32 + 0.5) * pi / 16.).sin_cos();
                let x = horizontal * cos;
                let y = horizontal * sin;
                let c = sx * x + sy * y + sz * mu;
                let rayleigh = 3. * (1. + c * c) / (16. * pi);
                let mie = (1. - g * g) / (4. * pi * (1. + g * g - 2. * g * c).max(1e-6).powf(1.5));
                let sky = std::array::from_fn(|k| r[k] * rayleigh + m[k] * mie + multiple[k]);
                result.add_diffuse([x, y, mu], light.radiance(mu, sky), pi / 256.);
            }
        }
        result
    }

    /// Upload the solar disk and view samples with denser spacing near the horizon.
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
            let [r, m, multiple] = self.sample(h, u * u.abs(), energy);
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
                        ambient[k] += weight * (r[k] * rayleigh + m[k] * mie + multiple[k]);
                    }
                }
            }
            data.push(if terms & 1 != 0 { r } else { [0.; 3] }, 0.);
            data.push(if terms & 1 != 0 { m } else { [0.; 3] }, 0.);
            data.push(if terms & 1 != 0 { multiple } else { [0.; 3] }, 0.);
        }
        ambient
    }
}
