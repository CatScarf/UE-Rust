use render_core::FShaderParameters;
use ue_engine::{AActor, FSceneView, directional_light::UDirectionalLightComponent};

/// Keep candidate bits in the same order as the visible instance rows.
pub struct FRayTracingInstanceCulling {
    columns: usize,
    tiles: usize,
    chunks: usize,
    masks: Vec<[u32; 4]>,
}

impl FRayTracingInstanceCulling {
    const TILE: usize = 32;

    /// Bin conservative projected bounds and directional shadow casters into 128-bit groups.
    pub fn build(
        view: &FSceneView,
        size: (u32, u32),
        actors: &[&AActor],
        lights: &[UDirectionalLightComponent],
    ) -> Self {
        let columns = (size.0 as usize).div_ceil(Self::TILE);
        let rows = (size.1 as usize).div_ceil(Self::TILE);
        let tiles = columns * rows;
        let chunks = actors.len().div_ceil(128);
        let count = tiles
            .saturating_add(actors.len().saturating_mul(lights.len()))
            .saturating_mul(chunks);
        // Use full traversal when the acceleration data would exceed the per-frame budget.
        if count > 1 << 20 || actors.len().saturating_pow(2).saturating_mul(lights.len()) > 1 << 22
        {
            return Self {
                columns,
                tiles,
                chunks: 0,
                masks: Vec::new(),
            };
        }
        let mut bins = Self {
            columns,
            tiles,
            chunks,
            masks: vec![[0; 4]; count],
        };
        for (i, actor) in actors.iter().enumerate() {
            let [left, top, right, bottom] = Self::bounds(view, actor, columns, rows);
            for y in top..bottom {
                for x in left..right {
                    bins.insert(y * columns + x, i);
                }
            }
        }
        for (l, light) in lights.iter().enumerate().filter(|(_, l)| l.cast_shadows) {
            for (i, receiver) in actors.iter().enumerate() {
                for (j, caster) in actors.iter().enumerate() {
                    if i != j && Self::overlap(receiver, caster, light.direction) {
                        bins.insert(tiles + l * actors.len() + i, j);
                    }
                }
            }
        }
        bins
    }

    /// Project all corners when the box lies in front of the eye.
    fn bounds(view: &FSceneView, actor: &AActor, columns: usize, rows: usize) -> [usize; 4] {
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        let mut behind = 0;
        for mask in 0..8 {
            let delta: [f32; 3] = std::array::from_fn(|a| {
                actor.location[a] - view.origin[a]
                    + actor.size[a] * if mask & (1 << a) == 0 { -0.5 } else { 0.5 }
            });
            let dot = |axis: [f32; 3]| axis.into_iter().zip(delta).map(|(a, d)| a * d).sum::<f32>();
            let z = if view.parallel { 1. } else { dot(view.forward) };
            if z <= 0. {
                behind += 1;
                continue;
            }
            let scale = view.focal / z;
            for (axis, p) in [
                view.center[0] + scale * dot(view.right),
                view.center[1] - scale * dot(view.up),
            ]
            .into_iter()
            .enumerate()
            {
                lo[axis] = lo[axis].min(p);
                hi[axis] = hi[axis].max(p);
            }
        }
        if behind == 8 {
            return [0; 4];
        }
        if behind != 0 {
            return [0, 0, columns, rows];
        }
        let first = |n: f32| (n - 1.) as usize / Self::TILE;
        let end = |n: f32| ((n + 1.) as usize / Self::TILE) + 1;
        [
            first(lo[0]).min(columns),
            first(lo[1]).min(rows),
            end(hi[0]).min(columns),
            end(hi[1]).min(rows),
        ]
    }

    /// Intersect the receiver swept toward the light with the caster's expanded slabs.
    fn overlap(receiver: &AActor, caster: &AActor, dir: [f32; 3]) -> bool {
        let mut near = 0_f32;
        let mut far = f32::INFINITY;
        for (i, d) in dir.into_iter().enumerate() {
            if d.abs() < 1e-6 {
                continue;
            }
            let center = caster.location[i] - receiver.location[i];
            let radius = (caster.size[i] + receiver.size[i]) * 0.5 + 0.05 + center.abs() * 1e-5;
            let a = (center - radius) / d;
            let b = (center + radius) / d;
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        near <= far
    }

    /// Mark one instance without disturbing ordering across word boundaries.
    fn insert(&mut self, bin: usize, i: usize) {
        self.masks[bin * self.chunks + i / 128][i / 32 % 4] |= 1 << (i % 32);
    }

    /// Reserve the descriptor and all mask rows before material offsets are computed.
    pub fn row_count(&self) -> usize {
        self.masks.len() + 1
    }

    /// Preserve the integer bit pattern in the structured scene stream.
    pub fn upload(&self, data: &mut FShaderParameters) {
        data.push(
            [self.columns as f32, self.tiles as f32, self.chunks as f32],
            Self::TILE as f32,
        );
        for mask in &self.masks {
            let [a, b, c, d] = mask.map(f32::from_bits);
            data.push([a, b, c], d);
        }
    }
}
