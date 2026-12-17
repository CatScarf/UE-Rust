use crate::light_rendering::FLocalLightSceneProxy;
use render_core::FShaderParameters;
use ue_engine::engine_types::FLightingChannels;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum ELumenLightType {
    Directional,
    Point,
    Spot,
    Rect,
}

struct FLumenPackedLight {
    origin: [f64; 3],
    inverse_radius: f32,
    color: [f32; 3],
    exponent: f32,
    direction: [f32; 3],
    tangent: [f32; 3],
    source_radius: f32,
    source_length: f32,
    spot_angles: [f32; 2],
    cone: [f32; 2],
    barn_cos_angle: f32,
    barn_length: f32,
    ies_index: f32,
    deferred_row: u32,
    kind: ELumenLightType,
    shadows: bool,
    influence: [f32; 4],
}

impl FLumenPackedLight {
    /// Retain the low position component separately until the shader enters translated space.
    fn split_origin(&self) -> ([f32; 3], [f32; 3]) {
        let high = self.origin.map(|x| x as f32);
        let low = std::array::from_fn(|axis| (self.origin[axis] - f64::from(high[axis])) as f32);
        (high, low)
    }

    /// Derive the enclosing sphere of a truncated cone on either side of the 45 degree threshold.
    fn cone_bounds(
        origin: [f64; 3],
        direction: [f32; 3],
        radius: f64,
        [sin, cos]: [f32; 2],
    ) -> [f32; 4] {
        let (distance, bound) = if cos < std::f32::consts::FRAC_1_SQRT_2 {
            (radius * f64::from(cos), radius * f64::from(sin))
        } else {
            let distance = radius / (2. * f64::from(cos));
            (distance, distance)
        };
        let center: [f32; 3] = std::array::from_fn(|axis| {
            (origin[axis] + distance * f64::from(direction[axis])) as f32
        });
        [center[0], center[1], center[2], bound as f32]
    }

    /// Keep the scene proxy's shadow decision independent of raster shadow-map resolution.
    fn local((deferred_row, proxy): (u32, &FLocalLightSceneProxy)) -> Self {
        let rect = proxy.is_rect;
        let spot = !rect && proxy.cone[1] > 0.;
        let [x, y, z] = proxy.position;
        let radius = proxy.attenuation_radius;
        let influence = if spot {
            Self::cone_bounds(
                proxy.origin,
                proxy.forward,
                f64::from(radius),
                proxy.outer_cone,
            )
        } else {
            [x, y, z, radius]
        };
        Self {
            origin: proxy.origin,
            inverse_radius: proxy.inv_radius,
            color: proxy.color.map(|x| x * proxy.indirect),
            exponent: proxy.exponent.max(0.),
            direction: proxy.forward.map(|x| -x),
            tangent: proxy.vertical,
            source_radius: proxy.source_radius,
            source_length: proxy.source_length,
            spot_angles: if spot { proxy.cone } else { [-2., 1.] },
            cone: proxy.outer_cone,
            barn_cos_angle: proxy.rect_barn_cos_angle,
            barn_length: proxy.rect_barn_length,
            ies_index: proxy.ies_index.map_or(-1., |i| i as f32),
            deferred_row,
            kind: if rect {
                ELumenLightType::Rect
            } else if spot {
                ELumenLightType::Spot
            } else {
                ELumenLightType::Point
            },
            shadows: proxy.cast_shadows,
            influence,
        }
    }

    /// Keep the three high light-function bits independent of the optional atlas index.
    fn flags(&self) -> u32 {
        let standalone = self.kind == ELumenLightType::Directional;
        (u32::from(self.shadows) << 31)
            | (u32::from(standalone) << 30)
            | (u32::from(self.shadows) << 29)
    }

    /// Encode the shader-visible nine-row record without exposing the host struct layout.
    fn write(&self, data: &mut FShaderParameters) {
        let (high, low) = self.split_origin();
        let channel_mask = u32::from(FLightingChannels::default().mask());
        let unit_scales = 0x3c00_3c00;
        data.push(high, f32::from_bits(channel_mask));
        data.push(low, self.inverse_radius);
        data.push(self.color, self.exponent);
        data.push(self.direction, f32::from_bits(unit_scales));
        data.push(self.tangent, self.source_radius);
        data.push(
            [self.spot_angles[0], self.spot_angles[1], self.ies_index],
            self.source_length,
        );
        data.push(
            [self.barn_cos_angle, self.barn_length, 0.],
            f32::from_bits(self.kind as u32),
        );
        data.push([self.cone[0], self.cone[1], 0.], 0.);
        data.push(
            [
                f32::from_bits(self.flags()),
                f32::from_bits(self.deferred_row),
                0.,
            ],
            0.,
        );
    }
}

#[derive(Default)]
pub(super) struct FLumenDirectLightingTaskData {
    lights: Vec<FLumenPackedLight>,
}

impl FLumenDirectLightingTaskData {
    /// Capture the atmosphere-adjusted sunlight used by this view before cascade allocation.
    pub(super) fn directional(
        &mut self,
        direction: [f32; 3],
        irradiance: [f32; 3],
        scale: f32,
        shadows: bool,
        angle: f32,
    ) {
        if scale <= 0. || !irradiance.iter().any(|&v| v > 0.) {
            return;
        }
        self.lights.push(FLumenPackedLight {
            origin: [0.; 3],
            inverse_radius: 0.,
            color: irradiance.map(|x| x * scale),
            exponent: 0.,
            direction,
            tangent: direction,
            source_radius: (angle.to_radians() * 0.5).sin(),
            source_length: 0.,
            spot_angles: [0.; 2],
            cone: [0., 1.],
            barn_cos_angle: 0.,
            barn_length: 0.,
            ies_index: -1.,
            deferred_row: 0,
            kind: ELumenLightType::Directional,
            shadows,
            influence: [0., 0., 0., 2_097_152.],
        });
    }

    /// Preserve scene order while dropping lights excluded from indirect lighting.
    pub(super) fn gather_local(&mut self, local_base: usize, lights: &[FLocalLightSceneProxy]) {
        let stride = crate::light_rendering::FLocalLightSceneProxy::STRIDE;
        self.lights.extend(
            lights
                .iter()
                .enumerate()
                .filter(|(_, light)| light.indirect > 0.)
                .map(|(idx, light)| {
                    FLumenPackedLight::local(((local_base + idx * stride) as u32, light))
                }),
        );
    }

    /// Return only bins occupied by a supported light type in this view.
    pub(super) fn dispatch_slots(&self) -> Vec<u32> {
        let mut kinds = [false; 3];
        let mut slots = Vec::new();
        for (index, light) in self.lights.iter().enumerate() {
            if light.kind == ELumenLightType::Directional {
                slots.push(3 + index as u32);
            } else {
                kinds[light.kind as usize - 1] = true;
            }
        }
        for (index, active) in kinds.into_iter().enumerate() {
            if active {
                slots.push(index as u32);
            }
        }
        slots
    }

    /// Append tightly packed light records followed by their independent culling spheres.
    pub(super) fn upload(
        &self,
        data: &mut FShaderParameters,
        base: usize,
    ) -> Result<[usize; 2], String> {
        let count = self.lights.len();
        if count > 1 << 14 {
            return Err(format!(
                "Cannot encode {count} lights in the 14-bit card light index"
            ));
        }
        let capacity = count.max(16).next_power_of_two();
        let end = base
            .checked_add(10 * capacity)
            .ok_or("Surface light range overflow")?;
        u32::try_from(end).map_err(|e| format!("Address surface lights through row {end}: {e}"))?;
        for light in &self.lights {
            light.write(data);
        }
        for _ in count..capacity {
            for _ in 0..9 {
                data.push([0.; 3], 0.);
            }
        }
        for light in &self.lights {
            let [x, y, z, r] = light.influence;
            data.push([x, y, z], r);
        }
        for _ in count..capacity {
            data.push([0.; 3], 1.);
        }
        Ok([base, count])
    }
}
