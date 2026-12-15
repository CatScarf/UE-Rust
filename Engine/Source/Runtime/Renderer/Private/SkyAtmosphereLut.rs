use super::FSkyAtmosphereSceneProxy;
use std::sync::Arc;
use ue_engine::sky_atmosphere::USkyAtmosphereComponent;

pub(super) type Spectrum = [f32; 3];

pub(super) struct FOpticalTable {
    pub extent: [u32; 2],
    pub texels: Arc<Vec<Spectrum>>,
}

pub(super) struct FAtmosphereLuts {
    pub medium: USkyAtmosphereComponent,
    pub transmission: FOpticalTable,
    pub multiple: FOpticalTable,
}

impl FOpticalTable {
    /// Evaluate an atmosphere transfer function at texel centers.
    fn generate(extent: [u32; 2], sample: impl Fn(f32, f32) -> Spectrum + Sync) -> Self {
        let [w, h] = extent;
        let mut texels = vec![[0.; 3]; (w * h) as usize];
        let evaluate = |first: usize, rows: &mut [Spectrum]| {
            for (i, row) in rows.chunks_exact_mut(w as usize).enumerate() {
                let v = ((first + i) as f32 + 0.5) / h as f32;
                for (x, texel) in row.iter_mut().enumerate() {
                    let u = (x as f32 + 0.5) / w as f32;
                    *texel = render_core::FFloat3Packed::new(sample(u, v)).rgb();
                }
            }
        };
        // Retain the integration order within each ray while distributing independent scanlines.
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
        let lines = (h as usize).div_ceil(workers);
        std::thread::scope(|scope| {
            let mut chunks = texels.chunks_mut(lines * w as usize).enumerate().rev();
            let local = chunks.next();
            for (index, rows) in chunks {
                let evaluate = &evaluate;
                scope.spawn(move || evaluate(index * lines, rows));
            }
            if let Some((index, rows)) = local {
                evaluate(index * lines, rows);
            }
        });
        Self {
            extent,
            texels: Arc::new(texels),
        }
    }

    /// Reproduce clamp sampling in normalized texture coordinates.
    pub fn sample(&self, u: f32, v: f32) -> Spectrum {
        let [w, h] = self.extent.map(|x| x as usize);
        let axis = |n: usize, t: f32| {
            let pos = (t * n as f32 - 0.5).clamp(0., (n - 1) as f32);
            let low = pos as usize;
            (low, (low + 1).min(n - 1), pos.fract())
        };
        let (x0, x1, s) = axis(w, u);
        let (y0, y1, t) = axis(h, v);
        std::array::from_fn(|c| {
            let row = |y: usize| {
                let a = self.texels[y * w + x0][c];
                let b = self.texels[y * w + x1][c];
                a + (b - a) * s
            };
            let top = row(y0);
            top + (row(y1) - top) * t
        })
    }

    /// Decode square-root transmittance after filtering along the atmospheric horizon.
    pub fn to_sun(
        &self,
        proxy: &FSkyAtmosphereSceneProxy<'_>,
        altitude: f32,
        cosine: f32,
    ) -> Spectrum {
        let (distance, blocked) = proxy.distance(altitude, cosine);
        if blocked {
            return [0.; 3];
        }
        let radius = proxy.sky.bottom_radius;
        let top = proxy.sky.atmosphere_height;
        let horizon = (top * (top + 2. * radius)).sqrt();
        let tangent = (altitude * (altitude + 2. * radius)).max(0.).sqrt();
        let vertical = top - altitude;
        let u = (distance - vertical) / (horizon + tangent - vertical);
        self.sample(u, tangent / horizon).map(|v| v * v)
    }
}

#[derive(Default)]
struct FScatteringIntegral {
    radiance: Spectrum,
    fraction: Spectrum,
}

impl FAtmosphereLuts {
    /// Share immutable optical properties across translucent lighting, captures and view cameras.
    pub fn get(proxy: &FSkyAtmosphereSceneProxy<'_>) -> Arc<Self> {
        thread_local! {
            static TABLES:std::cell::RefCell<Option<Arc<FAtmosphereLuts>>> =const {std::cell::RefCell::new(None)};
        }
        TABLES.with_borrow_mut(|cache| {
            if cache.as_ref().is_some_and(|lut| &lut.medium != proxy.sky) {
                *cache = None;
            }
            Arc::clone(cache.get_or_insert_with(|| Arc::new(Self::build(proxy))))
        })
    }

    /// Cache the light-independent transfer tables across views and sun motion.
    pub fn build(proxy: &FSkyAtmosphereSceneProxy<'_>) -> Self {
        let transmission =
            FOpticalTable::generate([256, 64], |u, v| Self::integrate_depth(proxy, u, v));
        let multiple = FOpticalTable::generate([32, 32], |u, v| {
            let height = proxy.sky.atmosphere_height * v;
            let mu = 2. * u - 1.;
            let up = Self::column(proxy, &transmission, height, mu, 1.);
            let down = Self::column(proxy, &transmission, height, mu, -1.);
            std::array::from_fn(|i| {
                let mean = (up.radiance[i] + down.radiance[i]) * 0.5;
                let albedo = (up.fraction[i] + down.fraction[i]) * 0.5;
                let series = (0..4).fold(1., |sum, _| 1. + albedo * sum);
                mean * series * proxy.sky.multi_scattering_factor
            })
        });
        Self {
            medium: proxy.sky.clone(),
            transmission,
            multiple,
        }
    }

    /// Invert the distance parameterization and integrate extinction toward the top boundary.
    fn integrate_depth(proxy: &FSkyAtmosphereSceneProxy<'_>, u: f32, v: f32) -> Spectrum {
        let ground = proxy.sky.bottom_radius;
        let top = proxy.sky.atmosphere_height;
        let horizon2 = top * (2. * ground + top);
        let rho2 = horizon2 * v * v;
        let radius = (rho2 + ground * ground).sqrt();
        let h = rho2 / (radius + ground);
        let shortest = top - h;
        let longest = (1. + v) * horizon2.sqrt();
        let length = shortest + u * (longest - shortest);
        let mu = ((horizon2 - rho2 - length * length) / (2. * radius * length)).clamp(-1., 1.);
        let ds = length / 10.;
        let mut tau = [0.; 3];
        for step in 0..10 {
            let z = proxy.altitude(h, mu, (step as f32 + 0.3) * ds);
            let (extinction, _, _) = proxy.medium(z);
            for (sum, coeff) in tau.iter_mut().zip(extinction) {
                *sum += coeff * ds;
            }
        }
        tau.map(|x| (-0.5 * x).exp())
    }

    /// Integrate the vertical hemisphere under unit illumination with a Lambertian ground.
    fn column(
        proxy: &FSkyAtmosphereSceneProxy<'_>,
        table: &FOpticalTable,
        h: f32,
        mu: f32,
        sign: f32,
    ) -> FScatteringIntegral {
        let mut integral = FScatteringIntegral::default();
        let mut throughput = [1.; 3];
        let distance = if sign > 0. {
            proxy.sky.atmosphere_height - h
        } else {
            h
        };
        let ds = distance / 15.;
        for i in 0..15 {
            let z = h + sign * ds * (i as f32 + 0.3);
            let (ext, r, m) = proxy.medium(z);
            let incident = table.to_sun(proxy, z, mu);
            for c in 0..3 {
                let scattering = proxy.sky.rayleigh[c] * r + proxy.sky.mie[c] * m;
                let t = (-ext[c] * ds).exp();
                let source = throughput[c] * scattering;
                integral.fraction[c] += source * ds;
                integral.radiance[c] += source * incident[c] * (1. - t) / ext[c].max(1e-9)
                    * (0.25 * std::f32::consts::FRAC_1_PI);
                throughput[c] *= t;
            }
        }
        if sign < 0. && mu > 0. {
            let incident = table.to_sun(proxy, 0., mu);
            for i in 0..3 {
                integral.radiance[i] += throughput[i]
                    * incident[i]
                    * proxy.sky.ground_albedo[i]
                    * mu
                    * std::f32::consts::FRAC_1_PI;
            }
        }
        integral
    }

    /// Evaluate the isotropic source term at a local sun elevation.
    pub fn indirect(&self, altitude: f32, mu: f32) -> Spectrum {
        self.multiple
            .sample(0.5 + 0.5 * mu, altitude / self.medium.atmosphere_height)
    }
}
