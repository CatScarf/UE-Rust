use super::{FSkyAtmosphereSceneProxy, light_rendering::FLocalLightSceneProxy};
use std::collections::HashMap;
use ue_engine::{FSceneView, UWorld, sky_light::FSHVectorRGB3};

type Vector = [f32; 3];

#[derive(Clone, Copy, Default)]
struct FVolumeLighting {
    ambient: Vector,
    directional: Vector,
}

impl FVolumeLighting {
    /// Project the first moment onto luminance to match the directional volume format.
    fn luminance([r, g, b]: Vector) -> f32 {
        r * 0.2126 + g * 0.7152 + b * 0.0722
    }

    /// Fold the cosine transfer and diffuse BRDF into the zeroth and first moments.
    fn inject(&mut self, direction: Vector, energy: Vector) {
        let weight = 0.25 * std::f32::consts::FRAC_1_PI;
        let magnitude = 2. * weight * Self::luminance(energy);
        for axis in 0..3 {
            self.ambient[axis] += energy[axis] * weight;
            self.directional[axis] += direction[axis] * magnitude;
        }
    }

    /// Accumulate in coefficient space before reconstructing the RGB directional terms.
    fn accumulate(&mut self, other: Self, weight: f32) {
        for i in 0..3 {
            self.ambient[i] += weight * other.ambient[i];
            self.directional[i] += weight * other.directional[i];
        }
    }

    /// Recover chroma from the ambient term and suppress negative harmonics.
    fn diffuse(self, normal: Vector, intensity: f32) -> Vector {
        let projection = self
            .directional
            .into_iter()
            .zip(normal)
            .map(|(a, b)| a * b)
            .sum::<f32>();
        let scale = (1. + intensity * projection / (Self::luminance(self.ambient) + 1e-5)).max(0.);
        self.ambient.map(|a| a * scale)
    }
}

struct FCascade {
    min: Vector,
    step: f32,
    cells: HashMap<[u8; 3], FVolumeLighting>,
}

impl FCascade {
    const DIM: f32 = 64.;
    const INNER: f32 = 1500.;
    const OUTER: f32 = 5000.;

    /// Bound the frustum segment by its corner distances to the far-weighted centroid.
    fn new(view: &FSceneView, near: f32, far: f32) -> Self {
        let width = view.rect.width().max(1) as f32;
        let height = view.rect.height().max(1) as f32;
        let (tan, ratio) = if view.parallel {
            (1., 1.)
        } else {
            let angle = (width * 0.5 / view.focal).atan().to_degrees().max(45.);
            let snapped = (angle + 10. - angle % 10.).to_radians();
            (snapped.tan(), height / width)
        };
        let distance = (near + far * 10.) / 11.;
        let radius = [near, far]
            .map(|z| {
                let x = (z * tan).min(Self::OUTER * 3_f32.sqrt());
                ((z - distance).powi(2) + x * x * (1. + ratio * ratio)).sqrt()
            })
            .into_iter()
            .fold(0., f32::max);
        let step = 2. * radius / Self::DIM;
        let min = std::array::from_fn(|i| {
            let center = view.origin[i] + distance * view.forward[i];
            center - center % step - radius
        });
        Self {
            min,
            step,
            cells: HashMap::new(),
        }
    }

    /// Convert world coordinates into normalized texture coordinates before edge clamping.
    fn uv(&self, position: Vector) -> Vector {
        std::array::from_fn(|i| (position[i] - self.min[i]) / (Self::DIM * self.step))
    }

    /// Fade all three axes independently across the overlap between cascades.
    fn border(uv: Vector, rate: f32) -> f32 {
        uv.into_iter()
            .map(|u| (u.min(1. - u) * rate).clamp(0., 1.))
            .product()
    }

    /// Populate only texels reached by translucent draws in this view.
    fn sample(&mut self, uv: Vector, lights: &FVolumeLights, outer: bool) -> FVolumeLighting {
        let xyz = uv.map(|u| (u * Self::DIM - 0.5).clamp(0., Self::DIM - 1.));
        let base = xyz.map(|v| v as u8);
        let frac = xyz.map(f32::fract);
        let mut result = FVolumeLighting::default();
        for mask in 0..8 {
            let mut key = base;
            let mut weight = 1.;
            for axis in 0..3 {
                if mask & (1 << axis) == 0 {
                    weight *= 1. - frac[axis];
                } else {
                    key[axis] += 1;
                    weight *= frac[axis];
                }
            }
            if weight == 0. {
                continue;
            }
            let cell = self.cells.entry(key).or_insert_with(|| {
                let center = key.map(|v| f32::from(v) + 0.5);
                let position = std::array::from_fn(|i| self.min[i] + center[i] * self.step);
                let border = if outer {
                    Self::border(
                        center.map(|v| (v * (1. + 4. / Self::DIM) - 2.) / Self::DIM),
                        10.,
                    )
                } else {
                    1.
                };
                lights.inject(position, self.step, border)
            });
            result.accumulate(*cell, weight);
        }
        result
    }
}

struct FVolumeLights {
    distant: FVolumeLighting,
    local: Vec<FLocalLightSceneProxy>,
    sky: FSHVectorRGB3,
}

impl FVolumeLights {
    /// Gather visible lights and capture the sun-attenuated sky once per view.
    fn new(world: &UWorld, view: &FSceneView) -> Result<Self, String> {
        let mut result = Self {
            distant: Default::default(),
            local: FLocalLightSceneProxy::collect(world, view, &Default::default())
                .map_err(|e| format!("Volume lights: {e}"))?,
            sky: Default::default(),
        };
        let Some(scene) = world.partition.as_ref() else {
            return Ok(result);
        };
        let visible = scene
            .lights
            .iter()
            .filter(|l| l.visible && l.affects_world && !view.hidden(world, l.owner));
        let sun = visible
            .clone()
            .filter(|l| l.atmosphere_sun_light && l.atmosphere_sun_light_index == 0)
            .max_by(|a, b| a.intensity.total_cmp(&b.intensity));
        let atmosphere = scene
            .atmospheres
            .iter()
            .find(|sky| sky.visible && sky.main_pass && !view.hidden(world, sky.owner));
        let proxy = atmosphere
            .zip(sun)
            .map(|(sky, sun)| FSkyAtmosphereSceneProxy { sky, sun });
        if let Some(sky) = &proxy
            && let Some(light) = scene.sky_lights.iter().find(|l| {
                l.visible && l.affects_world && l.captured_scene && !view.hidden(world, l.owner)
            })
        {
            let height = scene
                .transforms
                .get(light.owner)
                .ok_or("Sky light without a transform")?
                .translation[2] as f32;
            result.sky = sky.capture(light, height);
        }
        for light in visible {
            let mut energy = light.irradiance();
            if let Some(sky) = &proxy
                && std::ptr::eq(light, sky.sun)
            {
                for (v, t) in energy.iter_mut().zip(sky.transmission(0.)) {
                    *v *= t;
                }
            }
            result.distant.inject(light.direction, energy);
        }
        Ok(result)
    }

    /// Offset local light evaluation away from the singularity by half a cell.
    fn inject(&self, position: Vector, step: f32, border: f32) -> FVolumeLighting {
        let mut result = self.distant;
        if border == 0. {
            return result;
        }
        for light in &self.local {
            if let Some((direction, color)) = light.volume_radiance(position, step) {
                result.inject(direction, color.map(|c| c * border * border));
            }
        }
        result
    }
}

pub struct FTranslucencyLightingVolume {
    lights: FVolumeLights,
    inner: FCascade,
    outer: FCascade,
    exposure: f32,
}

impl FTranslucencyLightingVolume {
    /// Establish snapped inner and outer grids without allocating their untouched interiors.
    pub fn new(world: &UWorld, view: &FSceneView) -> Result<Self, String> {
        if !view.focal.is_finite() || view.focal <= 0. || !view.origin.iter().all(|v| v.is_finite())
        {
            return Err("Invalid translucency view".into());
        }
        Ok(Self {
            lights: FVolumeLights::new(world, view)
                .map_err(|e| format!("Prepare translucency: {e}"))?,
            inner: FCascade::new(view, 0., FCascade::INNER),
            outer: FCascade::new(view, FCascade::INNER, FCascade::OUTER),
            exposure: view.post_process.auto_exposure_bias.exp2(),
        })
    }

    /// Return the number of shared cell samples materialized by this view.
    pub fn resident_cells(&self) -> [usize; 2] {
        [self.inner.cells.len(), self.outer.cells.len()]
    }

    /// Blend the two coefficient fields and evaluate diffuse response along a sprite normal.
    pub fn sample(&mut self, position: Vector, normal: Vector, intensity: f32) -> Vector {
        let uv = self.inner.uv(position);
        let alpha = FCascade::border(uv, 6.);
        let mut field = FVolumeLighting::default();
        if alpha > 0. {
            field.accumulate(self.inner.sample(uv, &self.lights, false), alpha);
        }
        if alpha < 1. {
            field.accumulate(
                self.outer
                    .sample(self.outer.uv(position), &self.lights, true),
                1. - alpha,
            );
        }
        let diffuse = field.diffuse(normal, intensity);
        let sky = self.lights.sky.diffuse(normal);
        std::array::from_fn(|i| (diffuse[i] + sky[i]) * self.exposure)
    }
}
