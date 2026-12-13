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
            .saturating_add((tiles + actors.len()).saturating_mul(lights.len()))
            .saturating_mul(chunks);
        // Use full traversal when the acceleration data would exceed the per-frame budget.
        if count > 1 << 20
            || tiles
                .saturating_mul(actors.len())
                .saturating_mul(lights.len())
                > 1 << 22
            || actors.len().saturating_pow(2).saturating_mul(lights.len()) > 1 << 22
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
        if actors.is_empty() {
            return bins;
        }
        for (l, light) in lights.iter().enumerate().filter(|(_, l)| l.cast_shadows) {
            let base = tiles + actors.len() * lights.len() + tiles * l;
            for tile in 0..tiles {
                let planes =
                    Self::shadow_planes(view, tile % columns, tile / columns, light.direction);
                for (j, caster) in actors.iter().enumerate() {
                    if view.parallel || Self::inside(view, caster, &planes) {
                        bins.insert(base + tile, j);
                    }
                }
            }
            for (i, receiver) in actors.iter().enumerate() {
                for (j, caster) in actors.iter().enumerate() {
                    // A second triangle of the receiver can block the light.
                    if i == j || Self::overlap(receiver, caster, light.direction) {
                        bins.insert(tiles + l * actors.len() + i, j);
                    }
                }
            }
        }
        bins
    }

    /// Project a vector onto a culling plane.
    fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    /// Extend a perspective tile toward the sun using the silhouette edges of its cone.
    fn shadow_planes(view: &FSceneView, x: usize, y: usize, sun: [f32; 3]) -> [[f32; 3]; 8] {
        let corner = |u: usize, v: usize| {
            let dx = (u * Self::TILE) as f32 - view.center[0];
            let dy = view.center[1] - (v * Self::TILE) as f32;
            std::array::from_fn(|i| {
                view.forward[i] * view.focal + view.right[i] * dx + view.up[i] * dy
            })
        };
        let rays = [
            corner(x, y),
            corner(x + 1, y),
            corner(x + 1, y + 1),
            corner(x, y + 1),
        ];
        let cross = |[a, b, c]: [f32; 3], [d, e, f]: [f32; 3]| {
            [b * f - c * e, c * d - a * f, a * e - b * d]
        };
        let mut planes = [[0.; 3]; 8];
        for i in 0..4 {
            let current = rays[i];
            let next = rays[(i + 1) % 4];
            let prev = rays[(i + 3) % 4];
            let side = cross(current, next);
            let inward = if Self::dot(side, prev) < 0. {
                side.map(|v| -v)
            } else {
                side
            };
            if Self::dot(inward, sun) >= 0. {
                planes[i] = inward;
            }
            let edge = cross(current, sun);
            let a = Self::dot(edge, prev);
            let b = Self::dot(edge, next);
            if a >= 0. && b >= 0. {
                planes[i + 4] = edge;
            } else if a <= 0. && b <= 0. {
                planes[i + 4] = edge.map(|v| -v);
            }
        }
        planes
    }

    /// Include grazing casters, the shadow bias and roundoff in the support radius.
    fn inside(view: &FSceneView, actor: &AActor, planes: &[[f32; 3]]) -> bool {
        let delta: [f32; 3] = std::array::from_fn(|i| actor.location[i] - view.origin[i]);
        let half = std::array::from_fn(|i| actor.size[i] * 0.5 + 0.1 + delta[i].abs() * 1e-4);
        planes
            .iter()
            .all(|&n| Self::dot(n, delta) >= -Self::dot(n.map(f32::abs), half))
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
            let center = caster.location[i] - receiver.location[i];
            let radius = (caster.size[i] + receiver.size[i]) * 0.5 + 0.1 + center.abs() * 1e-5;
            if d == 0. {
                if center.abs() > radius {
                    return false;
                }
                continue;
            }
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
