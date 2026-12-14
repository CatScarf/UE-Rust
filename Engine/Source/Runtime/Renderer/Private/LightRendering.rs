use render_core::FShaderParameters;
use ue_engine::{FSceneView, UWorld};

pub(super) struct FLocalLightSceneProxy {
    position: [f32; 3],
    inv_radius: f32,
    color: [f32; 3],
    exponent: f32,
    forward: [f32; 3],
    indirect: f32,
    cone: [f32; 2],
    source_radius: f32,
    shadows: bool,
}

impl FLocalLightSceneProxy {
    /// Collect visible point and spot emitters without depending on mesh visibility.
    pub(super) fn collect(world: &UWorld, view: &FSceneView) -> Result<Vec<Self>, String> {
        let Some(partition) = &world.partition else {
            return Ok(Vec::new());
        };
        let mut lights = Vec::new();
        for light in &partition.local_lights {
            if view.hidden(world, light.owner) {
                continue;
            }
            let color = light.radiance();
            if color == [0.; 3] {
                continue;
            }
            if !color.iter().all(|v| v.is_finite()) {
                return Err(format!("Invalid brightness for actor {}", light.owner));
            }
            let transform = partition
                .transforms
                .get(light.owner)
                .ok_or_else(|| format!("Missing light transform {}", light.owner))?;
            let pose = light.world_transform(*transform);
            let position = pose.translation.map(|v| v as f32);
            let forward = pose.rotation.rotate([1., 0., 0.]).map(|v| v as f32);
            lights.push(Self {
                color,
                position,
                forward,
                inv_radius: light.attenuation_radius.recip(),
                exponent: if light.inverse_squared {
                    -1.
                } else {
                    light.falloff_exponent.max(0.)
                },
                indirect: light.indirect_lighting_intensity.max(0.),
                cone: light.spot_angles().unwrap_or([0.; 2]),
                source_radius: light.source_radius.max(0.),
                shadows: light.cast_shadows,
            });
        }
        Ok(lights)
    }

    /// Store local lights after directional records and before geometry ranges.
    pub(super) fn upload(&self, data: &mut FShaderParameters) {
        data.push(self.position, self.inv_radius);
        data.push(self.color, self.exponent);
        data.push(self.forward, self.indirect);
        data.push(
            [self.cone[0], self.cone[1], self.source_radius],
            f32::from(self.shadows),
        );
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
