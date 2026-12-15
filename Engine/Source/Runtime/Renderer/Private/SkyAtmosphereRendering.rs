#[path = "SkyAtmosphereLut.rs"]
mod lut;
use lut::FAtmosphereLuts;
use render_core::FShaderParameters;
use ue_engine::sky_atmosphere_common_data::FAtmosphereSetup;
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

pub(crate) struct FSkyAtmosphereRenderContext<'a> {
    pub component: [f64; 3],
    pub capture: [f64; 3],
    pub view: &'a ue_engine::FSceneView,
    pub second_light: Option<&'a UDirectionalLightComponent>,
    pub sky_material: Option<u8>,
}

impl FSkyAtmosphereSceneProxy<'_> {
    pub const SAMPLES: usize = 64;
    pub const VIEW_ROWS: usize = 4;
    pub const CAPTURE_ROWS: usize = 18 + Self::VIEW_ROWS;

    /// Bind the optical profile and independent view frames for the camera and sky light.
    pub(crate) fn upload_capture(
        &self,
        data: &mut FShaderParameters,
        context: FSkyAtmosphereRenderContext<'_>,
    ) {
        let FSkyAtmosphereRenderContext {
            component,
            capture,
            view,
            second_light,
            sky_material,
        } = context;
        let terms = sky_material.unwrap_or(3);
        let sky = self.sky;
        let setup = FAtmosphereSetup::new(sky, component);
        let energy = |source: &UDirectionalLightComponent| {
            let light = source.irradiance();
            std::array::from_fn(|c| light[c] * sky.sky_and_aerial_perspective_luminance_factor[c])
        };
        let illuminance = energy(self.sun);
        let camera = setup.sky_camera_position(view.origin.map(f64::from));
        let [forward, left, up] = FAtmosphereSetup::sky_view_lut_referential(camera, view.forward);
        let capture_position = setup.sky_camera_position(capture);
        let [capture_forward, capture_left, capture_up] =
            FAtmosphereSetup::sky_view_lut_referential(capture_position, [1., 0., 0.]);
        let rows = [
            (capture_position, setup.bottom_radius_km),
            (sky.mie, setup.top_radius_km),
            (sky.absorption, setup.mie_density_exp_scale),
            (setup.mie_extinction, setup.rayleigh_density_exp_scale),
            (sky.rayleigh, setup.absorption_density_0_layer_width),
            (sky.ozone, setup.absorption_density_linear_term[0]),
            (sky.ground_albedo, setup.absorption_density_constant_term[0]),
            (illuminance, setup.absorption_density_linear_term[1]),
            (sky.luminance, setup.absorption_density_constant_term[1]),
            (self.sun.direction, sky.anisotropy),
            (
                [
                    2.,
                    (32. * sky.trace_sample_count_scale).clamp(2., 32.),
                    1. / 150.,
                ],
                sky.multi_scattering_factor,
            ),
            self.sun.light_disk_luminance(),
            (
                second_light.map_or([0., 0., 1.], |s| s.direction),
                f32::from(second_light.is_some()),
            ),
            (
                second_light.map_or([0.; 3], energy),
                f32::from(sky_material.is_some()),
            ),
            second_light.map_or(
                ([0.; 3], 1.),
                UDirectionalLightComponent::light_disk_luminance,
            ),
            (capture_forward, 4.),
            (
                capture_left,
                (32. * sky.trace_sample_count_scale).clamp(4., 32.),
            ),
            (capture_up, 1. / 150.),
            (camera, terms as f32),
            (forward, 4.),
            (left, (32. * sky.trace_sample_count_scale).clamp(4., 32.)),
            (up, 1. / 150.),
        ];
        debug_assert_eq!(rows.len(), Self::CAPTURE_ROWS);
        for (rgb, w) in rows {
            data.push(rgb, w);
        }
    }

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
        let o = FAtmosphereSetup::new(s, [0.; 3]).absorption_density(h);
        (
            std::array::from_fn(|i| {
                s.rayleigh[i] * r + (s.mie[i] + s.absorption[i]) * m + s.ozone[i] * o
            }),
            r,
            m,
        )
    }

    /// Resolve the atmosphere properties for the selected directional light proxy.
    pub fn prepare_sun_light_proxy(&self, light: &UDirectionalLightComponent) -> [f32; 3] {
        FAtmosphereSetup::new(self.sky, [0.; 3]).get_transmittance_at_ground_level(light.direction)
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
        let maximum = (32. * self.sky.trace_sample_count_scale).clamp(4., 32.);
        let count = 4. + (maximum - 4.) * (length / 150.).min(1.);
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
        let energy = std::array::from_fn(|j| {
            energy[j]
                * self.sky.sky_and_aerial_perspective_luminance_factor[j]
                * self.sky.luminance[j]
        });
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

    /// Reduce the distant sky light independently of the main camera's altitude.
    pub(crate) fn distant_sky_light(
        &self,
        second: Option<&UDirectionalLightComponent>,
    ) -> [f32; 3] {
        let tables = FAtmosphereLuts::get(self);
        let sampler = FDistantSkyLight::new(self, &tables, second);
        sampler.render()
    }

    /// Upload the solar disk and view samples with denser spacing near the horizon.
    pub fn upload(&self, data: &mut FShaderParameters, z: f32, terms: u8) -> [f32; 3] {
        let ambient = self.distant_sky_light(None);
        let h = (z * 0.00001).clamp(0., self.sky.atmosphere_height);
        let irradiance = self.sun.irradiance();
        let energy = std::array::from_fn(|j| {
            irradiance[j]
                * self.sky.sky_and_aerial_perspective_luminance_factor[j]
                * self.sky.luminance[j]
        });
        let edge = (self.sun.source_angle.clamp(0., 180.).to_radians() * 0.5).cos();
        let trans = self.transmission(h);
        let (disk, _) = self.sun.light_disk_luminance();
        data.push(self.sun.direction, edge);
        data.push(
            std::array::from_fn(|j| {
                if terms & 2 != 0 {
                    disk[j] * trans[j]
                } else {
                    0.
                }
            }),
            self.sky.anisotropy,
        );
        for i in 0..Self::SAMPLES {
            let u = 2. * i as f32 / (Self::SAMPLES - 1) as f32 - 1.;
            let [r, m, multiple] = self.sample(h, u * u.abs(), energy);

            data.push(if terms & 1 != 0 { r } else { [0.; 3] }, 0.);
            data.push(if terms & 1 != 0 { m } else { [0.; 3] }, 0.);
            data.push(if terms & 1 != 0 { multiple } else { [0.; 3] }, 0.);
        }
        ambient
    }
}

struct FUniformSphereSamplesBuffer {
    samples: [[f32; 3]; 64],
}

impl FUniformSphereSamplesBuffer {
    /// Populate a stratified unit sphere in the same lane order as the sky light dispatch.
    fn new() -> Self {
        let mut random = ue_core::random_stream::FRandomStream::new(0xde4d_c0de_u32 as i32);
        let mut samples = [[0.; 3]; 64];
        for i in 0..8 {
            for j in 0..8 {
                let u = (i as f32 + random.get_fraction()) * 0.125;
                let v = (j as f32 + random.get_fraction()) * 0.125;
                let z = 1. - 2. * u;
                let radius = (1. - z * z).sqrt();
                let azimuth = std::f32::consts::TAU * v;
                samples[j * 8 + i] = [radius * azimuth.cos(), radius * azimuth.sin(), z];
            }
        }
        Self { samples }
    }

    /// Share the fixed light-independent distribution across views.
    fn get() -> &'static Self {
        static BUFFER: std::sync::OnceLock<FUniformSphereSamplesBuffer> =
            std::sync::OnceLock::new();
        BUFFER.get_or_init(Self::new)
    }
}

struct FAtmosphereLight {
    direction: [f32; 3],
    illuminance: [f32; 3],
}

struct FDistantSkyLight<'a> {
    proxy: &'a FSkyAtmosphereSceneProxy<'a>,
    tables: &'a FAtmosphereLuts,
    lights: [Option<FAtmosphereLight>; 2],
}

impl<'a> FDistantSkyLight<'a> {
    /// Resolve outer-space light intensities before the ten-sample uniform phase integration.
    fn new(
        proxy: &'a FSkyAtmosphereSceneProxy<'a>,
        tables: &'a FAtmosphereLuts,
        second: Option<&UDirectionalLightComponent>,
    ) -> Self {
        let lights = [Some(proxy.sun), second].map(|source| {
            source.map(|light| {
                let energy = light.irradiance();
                let scale = proxy.sky.sky_and_aerial_perspective_luminance_factor;
                FAtmosphereLight {
                    direction: light.direction,
                    illuminance: std::array::from_fn(|i| energy[i] * scale[i]),
                }
            })
        });
        Self {
            proxy,
            tables,
            lights,
        }
    }

    /// Intersect a normalized sky ray with the virtual planet or atmosphere.
    fn intersections(origin: [f32; 3], direction: [f32; 3], radius: f32) -> Option<[f32; 2]> {
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let a = dot(direction, direction);
        let b = 2. * dot(direction, origin);
        let c = dot(origin, origin) - radius * radius;
        let discriminant = b * b - 4. * a * c;
        if discriminant < 0. || a == 0. {
            return None;
        }
        let root = discriminant.sqrt();
        let near = (-b - root) / (2. * a);
        let far = (-b + root) / (2. * a);
        (far >= 0.).then_some([near, far])
    }

    /// Stop at the ground for downward rays or at the atmosphere's far boundary.
    fn path_length(&self, origin: [f32; 3], direction: [f32; 3]) -> f32 {
        let bottom = self.proxy.sky.bottom_radius;
        let top = bottom + self.proxy.sky.atmosphere_height;
        let Some([_, far]) = Self::intersections(origin, direction, top) else {
            return 0.;
        };
        Self::intersections(origin, direction, bottom).map_or(far, |[near, _]| near.max(0.))
    }

    /// Combine planet visibility and isotropic multiple scattering for both atmospheric lights.
    fn source(&self, point: [f32; 3], height: f32, scattering: [f32; 3]) -> [f32; 3] {
        let up = point.map(|x| x / height);
        let shadow_origin = std::array::from_fn(|i| point[i] - 0.001 * up[i]);
        let bottom = self.proxy.sky.bottom_radius;
        let altitude = height - bottom;
        let phase = 1. / (4. * std::f32::consts::PI);
        let mut result = [0.; 3];
        for light in self.lights.iter().flatten() {
            let direction = light.direction;
            let cosine = direction[0] * up[0] + direction[1] * up[1] + direction[2] * up[2];
            let direct = if Self::intersections(shadow_origin, direction, bottom).is_some() {
                [0.; 3]
            } else {
                self.tables
                    .transmission
                    .to_sun(self.proxy, altitude, cosine)
            };
            let multiple = self.tables.indirect(altitude, cosine);
            for (i, channel) in result.iter_mut().enumerate() {
                let single = direct[i] * (scattering[i] * phase);
                *channel += light.illuminance[i] * (single + multiple[i] * scattering[i]);
            }
        }
        result
    }

    /// Accumulate segment radiance with the analytical integral of extinction.
    fn trace(&self, direction: [f32; 3]) -> [f32; 3] {
        let sky = self.proxy.sky;
        let origin = [0., 0., sky.bottom_radius + 6.];
        let distance = self.path_length(origin, direction);
        let step = distance / 10.;
        let mut through = [1.; 3];
        let mut radiance = [0.; 3];
        for sample in 0..10 {
            let t = distance * (sample as f32 + 0.3) / 10.;
            let p = std::array::from_fn(|i| origin[i] + t * direction[i]);
            let h = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            let (ext, r, m) = self.proxy.medium((h - sky.bottom_radius).max(0.));
            let scattering = std::array::from_fn(|i| sky.mie[i] * m + sky.rayleigh[i] * r);
            let source = self.source(p, h, scattering);
            for (i, channel) in radiance.iter_mut().enumerate() {
                let transmission = (-ext[i] * step).exp();
                let integral = (source[i] - source[i] * transmission) / ext[i].max(1e-9);
                *channel += through[i] * integral;
                through[i] *= transmission;
            }
        }
        std::array::from_fn(|i| radiance[i] * sky.luminance[i])
    }

    /// Preserve the shader's reduction order and solid-angle normalization.
    fn render(&self) -> [f32; 3] {
        let mut values = FUniformSphereSamplesBuffer::get()
            .samples
            .map(|ray| self.trace(ray));
        for stride in [32, 16, 8, 4, 2, 1] {
            let (left, right) = values.split_at_mut(stride);
            for (a, b) in left.iter_mut().zip(right) {
                for (sum, x) in a.iter_mut().zip(b) {
                    *sum += *x;
                }
            }
        }
        let sphere = 4. * std::f32::consts::PI;
        values[0].map(|v| (v * (sphere / 64.)) * (1. / sphere))
    }
}
