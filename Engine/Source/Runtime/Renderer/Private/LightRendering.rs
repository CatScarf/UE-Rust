use render_core::FShaderParameters;
use ue_engine::{FSceneView, UWorld};

pub(super) struct FLocalLightSceneProxy {
    pub(super) position: [f32; 3],
    pub(super) inv_radius: f32,
    pub(super) color: [f32; 3],
    pub(super) total_color: [f32; 3],
    pub(super) exponent: f32,
    pub(super) origin: [f64; 3],
    pub(super) attenuation_radius: f32,
    pub(super) source_length: f32,
    pub(super) outer_cone: [f32; 2],
    pub(super) cast_shadows: bool,
    pub(super) forward: [f32; 3],
    pub(super) lateral: [f32; 3],
    pub(super) vertical: [f32; 3],
    pub(super) indirect: f32,
    pub(super) scattering: f32,
    pub(super) cone: [f32; 2],
    pub(super) source_radius: f32,
    pub(super) is_rect: bool,
    pub(super) rect_barn_cos_angle: f32,
    pub(super) rect_barn_length: f32,
    pub(super) ies_index: Option<u32>,
    pub(super) component: Option<usize>,
    pub(super) lf_tan_outer: f32,
    pub(super) lf_inv_scale: [f32; 3],
    pub(super) lf_fade_distance: f32,
    pub(super) lf_disabled_brightness: f32,
    pub(super) shadows: bool,
    pub(super) shadow_resolution: f32,
    shadow_bias: f32,
    shadow_slope_bias: f32,
    shadow_sharpen: f32,
    shadow_fade: f32,
}

impl FLocalLightSceneProxy {
    pub(super) const STRIDE: usize = 8;

    /// Collect visible point, spot and rectangular area emitters without mesh visibility checks.
    pub(super) fn collect(
        world: &UWorld,
        view: &FSceneView,
        ies_indices: &std::collections::BTreeMap<String, usize>,
    ) -> Result<Vec<Self>, String> {
        let Some(partition) = &world.partition else {
            return Ok(Vec::new());
        };
        let mut lights = Vec::new();
        for (component_index, light) in partition.local_lights.iter().enumerate() {
            if view.hidden(world, light.owner) {
                continue;
            }
            let total_color = light.radiance();
            if total_color == [0.; 3] {
                continue;
            }
            if !total_color.iter().all(|v| v.is_finite()) {
                return Err(format!("Invalid brightness for actor {}", light.owner));
            }
            let transform = partition
                .transforms
                .get(light.owner)
                .ok_or_else(|| format!("Missing light transform {}", light.owner))?;
            let pose = light.world_transform(*transform);
            let position = pose.translation.map(|v| v as f32);
            let forward = pose.rotation.rotate([1., 0., 0.]).map(|v| v as f32);
            let spot = light.cone_angles.is_some();
            let distance = position
                .iter()
                .zip(view.origin)
                .map(|(a, b)| (a - b) * (a - b))
                .sum::<f32>()
                .sqrt();
            let radius =
                view.focal.max(view.focal_y()) * light.attenuation_radius / distance.max(1.);
            let shadow_resolution =
                Self::projected_resolution(radius, spot, light.shadow_resolution_scale);
            let shadow_fade = Self::fade(shadow_resolution);
            let outer_cone = light.cone_angles.map_or([0., 1.], |[inner, outer]| {
                let inner = inner.clamp(0., 88.9).to_radians();
                let angle = outer
                    .to_radians()
                    .clamp(inner + 0.001, 88.9f32.to_radians() + 0.001);
                [angle.sin(), angle.cos()]
            });
            let (
                color,
                source_radius,
                source_length,
                is_rect,
                rect_barn_cos_angle,
                rect_barn_length,
                lf_tan_outer,
            ) = if let Some(area) = light.rect {
                let w = area.clamped_width();
                let h = area.clamped_height();
                let tan = if area.light_function_cone_angle > 0. {
                    area.light_function_cone_angle
                        .clamp(0., 89.)
                        .to_radians()
                        .tan()
                } else {
                    0.
                };
                (
                    total_color.map(|c| c / (w * h)),
                    0.5 * w,
                    0.5 * h,
                    true,
                    area.barn_door_cos_angle(),
                    area.effective_barn_door_length(),
                    tan,
                )
            } else {
                let tan = if spot && outer_cone[1] > 1e-4 {
                    outer_cone[0] / outer_cone[1]
                } else {
                    0.
                };
                (
                    total_color,
                    light.source_radius.max(0.),
                    light.source_length.max(0.),
                    false,
                    0.,
                    0.,
                    tan,
                )
            };
            let [sx, sy, sz] = light.light_function_scale;
            let inv = |s: f32| if s.abs() > 1e-6 { s.recip() } else { 0. };
            let ies_index = light
                .ies_profile
                .as_ref()
                .and_then(|path| ies_indices.get(path))
                .map(|&idx| idx as u32);
            lights.push(Self {
                color,
                total_color,
                position,
                forward,
                lateral: pose.rotation.rotate([0., 1., 0.]).map(|v| v as f32),
                vertical: pose.rotation.rotate([0., 0., 1.]).map(|v| v as f32),
                inv_radius: light.attenuation_radius.recip(),
                exponent: if is_rect || light.inverse_squared {
                    -1.
                } else {
                    light.falloff_exponent.max(0.)
                },
                indirect: light.indirect_lighting_intensity.max(0.),
                scattering: light.volumetric_scattering_intensity.max(0.),
                cone: if is_rect {
                    [0.; 2]
                } else {
                    light.spot_angles().unwrap_or([0.; 2])
                },
                origin: pose.translation,
                cast_shadows: light.cast_shadows,
                attenuation_radius: light.attenuation_radius,
                source_length,
                outer_cone,
                source_radius,
                is_rect,
                rect_barn_cos_angle,
                rect_barn_length,
                ies_index,
                component: Some(component_index),
                lf_tan_outer,
                lf_inv_scale: [inv(sz), inv(sy), inv(sx)],
                lf_fade_distance: light.light_function_fade_distance,
                lf_disabled_brightness: light.light_function_disabled_brightness,
                shadows: light.cast_shadows && shadow_fade > 1. / 256.,
                shadow_resolution,
                shadow_fade,
                shadow_bias: light.shadow_bias.max(0.),
                shadow_slope_bias: light.shadow_slope_bias.max(0.),
                shadow_sharpen: light.shadow_sharpen.clamp(0., 1.),
            });
        }
        for light in world
            .mesh_particles
            .iter()
            .filter_map(|p| p.light)
            .chain(world.sprite_lights.iter().copied())
        {
            if !light
                .position
                .iter()
                .chain(&light.color)
                .chain([&light.radius, &light.exponent])
                .all(|v| v.is_finite())
                || light.radius <= 0.
            {
                return Err("Invalid particle light".into());
            }
            lights.push(Self {
                position: light.position,
                color: light.color,
                total_color: light.color,
                inv_radius: light.radius.recip(),
                exponent: light.exponent,
                forward: [1., 0., 0.],
                lateral: [0., 1., 0.],
                vertical: [0., 0., 1.],
                indirect: 0.,
                scattering: 0.,
                cone: [0.; 2],
                origin: light.position.map(f64::from),
                cast_shadows: false,
                attenuation_radius: light.radius,
                source_length: 0.,
                outer_cone: [0., 1.],
                source_radius: 0.,
                is_rect: false,
                rect_barn_cos_angle: 0.,
                rect_barn_length: 0.,
                ies_index: None,
                component: None,
                lf_tan_outer: 0.,
                lf_inv_scale: [0.; 3],
                lf_fade_distance: 0.,
                lf_disabled_brightness: 0.,
                shadows: false,
                shadow_resolution: 0.,
                shadow_bias: 0.,
                shadow_slope_bias: 0.,
                shadow_sharpen: 0.,
                shadow_fade: 0.,
            });
        }
        Ok(lights)
    }

    /// Evaluate radial falloff and the spot cone at a translucent lighting cell.
    pub(super) fn volume_radiance(
        &self,
        position: [f32; 3],
        step: f32,
    ) -> Option<([f32; 3], [f32; 3])> {
        let delta: [f32; 3] = std::array::from_fn(|i| self.position[i] - position[i]);
        let squared = delta.iter().map(|v| v * v).sum::<f32>();
        if squared * self.inv_radius * self.inv_radius >= 1. {
            return None;
        }
        let length = squared.sqrt();
        let direction = delta.map(|d| d / length.max(f32::EPSILON));
        let distance = length + step * 0.5;
        let normalized = (distance * self.inv_radius).powi(2);
        if normalized >= 1. {
            return None;
        }
        let (cone, exponent) = if self.is_rect {
            let outer = 89.001f32.to_radians().cos();
            let inner = 70f32.to_radians().cos();
            ([outer, (inner - outer).recip()], 8.)
        } else {
            (self.cone, self.exponent)
        };
        let mut attenuation = if exponent < 0. {
            (1. - normalized * normalized).powi(2) / (1. + distance * distance)
        } else {
            (1. - normalized).powf(exponent)
        };
        if cone[1] > 0. {
            let alignment = -direction
                .into_iter()
                .zip(self.forward)
                .map(|(d, v)| d * v)
                .sum::<f32>();
            attenuation *= ((alignment - cone[0]) * cone[1]).clamp(0., 1.).powi(2);
        }
        (attenuation > 0.).then(|| (direction, self.total_color.map(|v| v * attenuation)))
    }

    /// Apply quality increases before the resolution cap and softness reductions afterwards.
    fn projected_resolution(radius: f32, spot: bool, scale: f32) -> f32 {
        let density = 4. / std::f32::consts::PI * if spot { 2. } else { 1. };
        let pixels = radius * density;
        (pixels * scale.max(1.)).min(1024.) * scale.clamp(0., 1.)
    }

    /// Fade between the minimum and full-shadow screen sizes.
    fn fade(resolution: f32) -> f32 {
        if resolution >= 64. {
            return 1.;
        }
        if resolution <= 32. {
            return 0.;
        }
        let first = (1_f32 / 32.).sqrt().sqrt();
        let ratio = ((resolution - 32.) / 32.).sqrt().sqrt();
        ((ratio - first) / (1. - first)).clamp(0., 1.)
    }

    /// Convert the projected shadow bias into light-space distance before reversed-Z comparison.
    pub(super) fn filter(&self, resolution: u32, near: f32) -> [f32; 4] {
        let range = (self.inv_radius.recip() - near).max(0.);
        let scale = 1024. * self.shadow_bias / resolution as f32;
        let bias = if self.cone[1] > 0. {
            (3. * scale).min(0.1 * range)
        } else {
            0.02 * scale * range
        };
        [
            bias,
            3. * self.shadow_slope_bias,
            1. + 7. * self.shadow_sharpen,
            self.shadow_fade,
        ]
    }

    /// Store eight-row local light records including rect area, IES and light function data.
    pub(super) fn upload(
        &self,
        data: &mut FShaderParameters,
        shadow: Option<usize>,
        lf_program: Option<usize>,
    ) {
        data.push(self.position, self.inv_radius);
        data.push(self.color, self.exponent);
        data.push(self.forward, self.indirect);
        data.push(
            [self.cone[0], self.cone[1], self.source_radius],
            shadow.map_or(f32::from(self.shadows), |row| row as f32),
        );
        data.push(self.lateral, self.source_length);
        let ies_bits = self.ies_index.map_or(0u32, |i| (i + 1).min(0xffff));
        let dis_bits =
            u32::from(ue_core::float16::FFloat16::encode(self.lf_disabled_brightness, false).0);
        data.push(self.vertical, f32::from_bits(ies_bits | (dis_bits << 16)));
        data.push(
            [
                self.rect_barn_cos_angle,
                self.rect_barn_length,
                lf_program.map_or(0., |row| row as f32),
            ],
            self.lf_tan_outer,
        );
        data.push(self.lf_inv_scale, self.lf_fade_distance);
    }
}

#[derive(Default)]
pub(super) struct FLightInteractionMask {
    rows: Vec<[u32; 4]>,
    pub interactions: usize,
}

impl FLightInteractionMask {
    /// Cull receivers and shadow casters against each local attenuation sphere.
    pub(super) fn build(lights: &[FLocalLightSceneProxy], actors: &[&ue_engine::AActor]) -> Self {
        let chunks = actors.len().div_ceil(128);
        let count = chunks.saturating_mul(lights.len());
        if count == 0 || count > 1 << 18 {
            return Self::default();
        }
        let mut result = Self {
            rows: vec![[0; 4]; count],
            interactions: 0,
        };
        for (index, light) in lights.iter().enumerate() {
            let radius = light.inv_radius.recip();
            for (id, actor) in actors.iter().enumerate() {
                let mut distance_squared = 0.;
                for axis in 0..3 {
                    let delta = (light.position[axis] - actor.location[axis]).abs();
                    let outside = (delta - 0.5 * actor.size[axis]).max(0.);
                    distance_squared += outside * outside;
                }
                if distance_squared > radius * radius {
                    continue;
                }
                let mask = &mut result.rows[index * chunks + id / 128];
                mask[id / 32 % 4] |= 1 << (id % 32);
                result.interactions += 1;
            }
        }
        result
    }

    /// Skip the mask lookup when the scene requires unbounded traversal.
    pub(super) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Reserve light interactions before assigning offsets to material programs.
    pub(super) fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Preserve all four packed bitsets in each GPU row.
    pub(super) fn upload(&self, data: &mut FShaderParameters) {
        for row in &self.rows {
            let [a, b, c, d] = row.map(f32::from_bits);
            data.push([a, b, c], d);
        }
    }
}
