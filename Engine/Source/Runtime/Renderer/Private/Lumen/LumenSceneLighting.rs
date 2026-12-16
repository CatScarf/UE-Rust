use crate::lumen_mesh_cards::{FLumenCard, FLumenMeshCards, PHYSICAL_PAGE_SIZE};
use crate::lumen_scene::FLumenPageTableEntry;
use crate::lumen_scene_rendering::FLumenCardRenderer;
use render_core::FShaderParameters;
use std::array::from_fn;
use ue_engine::FSceneView;

const CARD_TILE_SIZE: u32 = 8;
const HISTOGRAM_SIZE: usize = 16;
const GROUP_SIZE: usize = 64;

type Vector = [f32; 3];

/// Compute an ordered three-component projection.
fn dot(a: Vector, b: Vector) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

struct FPlane {
    normal: Vector,
    w: f32,
}

impl FPlane {
    /// Extract a normalized outward plane from the world-to-clip columns.
    fn extract(a: [f32; 4], b: [f32; 4], sign: f32) -> Self {
        let xyz = from_fn(|i| a[i] + sign * b[i]);
        let length_sq = dot(xyz, xyz);
        if length_sq <= 1.0e-10_f32 {
            return Self {
                normal: [0.; 3],
                w: 0.,
            };
        }
        let inv_length = length_sq.sqrt().recip();
        Self {
            normal: xyz.map(|v| -v * inv_length),
            w: (a[3] + sign * b[3]) * inv_length,
        }
    }

    /// Reject an axis-aligned translated box beyond the priority margin.
    fn near(&self, center: Vector, extent: Vector, margin: f32) -> bool {
        dot(self.normal, center) + self.w <= dot(self.normal.map(f32::abs), extent) + margin
    }
}

pub struct FLumenViewOrigin {
    origin: Vector,
    planes: [FPlane; 5],
}

impl FLumenViewOrigin {
    /// Build the five reverse-Z priority planes from the camera's world projection.
    pub fn new(view: &FSceneView) -> Self {
        let [right, up, forward] = view.view_axes();
        let [sx, sy] = view.projection_scale();
        let origin = view.origin.map(f64::from);
        let column = |basis: [f64; 3], scale: f64, offset: f64| {
            let distance = basis[0] * origin[0] + basis[1] * origin[1] + basis[2] * origin[2];
            [
                (basis[0] * scale) as f32,
                (basis[1] * scale) as f32,
                (basis[2] * scale) as f32,
                (offset - distance * scale) as f32,
            ]
        };
        let x = column(right, sx, 0.);
        let y = column(up, sy, 0.);
        let (z, w) = if view.parallel {
            (column(forward, -1., 2.), [0., 0., 0., 1.])
        } else {
            ([0., 0., 0., view.near_clip_plane], column(forward, 1., 0.))
        };
        Self {
            origin: view.origin,
            planes: [
                FPlane::extract(w, z, -1.),
                FPlane::extract(w, x, 1.),
                FPlane::extract(w, x, -1.),
                FPlane::extract(w, y, -1.),
                FPlane::extract(w, y, 1.),
            ],
        }
    }
}

struct FCardPageBounds {
    center: Vector,
    extent: Vector,
}

impl FCardPageBounds {
    /// Reconstruct the complete card slab including the shared texel borders.
    fn new(card: &FLumenCard, page: &FLumenPageTableEntry) -> Self {
        let [u0, v0, u1, v1] = page.card_uv_rect;
        let point = |u: f32, v: f32, depth: f32| {
            let [x, y, z] = card.world_extent;
            [
                x * (1. - 2. * (1. - u)),
                y * (1. - 2. * v),
                -(2. * depth - 1.) * z,
            ]
        };
        let lo = point(u0, v1, 1.);
        let hi = point(u1, v0, 0.);
        Self {
            center: from_fn(|i| 0.5 * (hi[i] + lo[i])),
            extent: from_fn(|i| 0.5 * (hi[i] - lo[i])),
        }
    }

    /// Weight the nearest oriented box distance and the union of padded frusta.
    fn update_speed(
        &self,
        card: &FLumenCard,
        views: &[FLumenViewOrigin],
        settings: ue_engine::scalability::FSurfaceCacheSettings,
    ) -> f32 {
        let margin = settings.lighting.frustum_distance();
        let axes = card.world_axes;
        let rows: [Vector; 3] = from_fn(|i| from_fn(|j| axes[j][i]));
        let world_extent = rows.map(|row| dot(row.map(f32::abs), self.extent));
        let world_offset = rows.map(|row| dot(row, self.center));
        let mut near = false;
        let mut distance = 100000000_f32;
        for view in views {
            let relative = from_fn(|i| view.origin[i] - card.world_origin[i] as f32);
            let eye = axes.map(|axis| dot(relative, axis));
            let delta = from_fn(|i| ((eye[i] - self.center[i]).abs() - self.extent[i]).max(0.));
            distance = distance.min(dot(delta, delta).sqrt());
            let translated = from_fn(|i| {
                world_offset[i] + (card.world_origin[i] - f64::from(view.origin[i])) as f32
            });
            near |= margin >= 0.
                && view
                    .planes
                    .iter()
                    .all(|plane| plane.near(translated, world_extent, margin));
        }
        let speed =
            (1. + (distance * settings.scene_view.clipmap_extent().recip()).max(0.)).recip();
        if near { 2. * speed } else { speed }
    }
}

#[derive(Default, Clone, Copy)]
struct FCardPageUpdateData {
    last: [u32; 2],
    temporal: [u32; 2],
}

impl FCardPageUpdateData {
    /// Map page age to the logarithmic priority buckets before integer conversion.
    fn priorities(&self, frame: u32, speed: f32) -> [usize; 2] {
        self.last.map(|last| {
            let age = if last == 0 {
                2048
            } else {
                frame.wrapping_sub(last)
            };
            let importance = (4. * age as f32 * speed).max(1.).log2();
            let last_bucket = (HISTOGRAM_SIZE - 1) as f32;
            (last_bucket - importance.clamp(0., last_bucket)) as usize
        })
    }

    /// Store indirect and direct temporal counters in shader order.
    fn words(&self) -> [u32; 4] {
        [
            self.last[0],
            self.last[1],
            self.temporal[1],
            self.temporal[0],
        ]
    }
}

#[derive(Default)]
pub struct FLumenCardUpdateContext {
    histogram: [u32; HISTOGRAM_SIZE],
    max_tiles: u32,
    cutoff: [u32; 2],
    allocator: [u32; 2],
    pub pages: Vec<u32>,
}

impl FLumenCardUpdateContext {
    /// Round the per-axis budget up to full tiles and reserve one full page.
    fn reset(&mut self, size: [u32; 2], factor: f32, speed: f32) {
        let update_factor = (factor / speed.clamp(0.5, 16.)).round().clamp(1., 1024.);
        let scale = update_factor.sqrt().recip();
        self.max_tiles = size
            .map(|n| {
                let pixels = (n as f32 * scale + 0.5) as u32;
                pixels
                    .div_ceil(CARD_TILE_SIZE)
                    .max(PHYSICAL_PAGE_SIZE / CARD_TILE_SIZE)
            })
            .into_iter()
            .product();
        self.histogram.fill(0);
        self.allocator = [0; 2];
        self.pages.clear();
    }

    /// Select the final partially funded priority bucket by inclusive prefix sum.
    fn compute_max_update_bucket(&mut self) {
        let mut remaining = self.max_tiles;
        for (i, &count) in self.histogram.iter().enumerate() {
            if count >= remaining {
                self.cutoff = [i as u32, remaining];
                return;
            }
            remaining -= count;
        }
        self.cutoff = [HISTOGRAM_SIZE as u32, 0];
    }

    /// Reserve complete pages with independent counters for the cutoff and total.
    fn allocate(&mut self, index: u32, bucket: u32, tiles: u32) -> bool {
        let [limit, available] = self.cutoff;
        if bucket > limit {
            return false;
        }
        if bucket == limit {
            self.allocator[1] += tiles;
            if self.allocator[1] > available {
                return false;
            }
        }
        self.allocator[0] += tiles;
        if self.allocator[0] > self.max_tiles {
            return false;
        }
        self.pages.push(index);
        true
    }
}

#[derive(Default)]
pub struct FLumenSceneLighting {
    history: Vec<FCardPageUpdateData>,
    packed: Vec<u32>,
    tile_counts: Vec<u32>,
    tile_widths: Vec<u32>,
    pub direct_tiles: Vec<u32>,
    pub indirect_tiles: Vec<u32>,
    pub contexts: [FLumenCardUpdateContext; 2],
}

impl FLumenSceneLighting {
    /// Accumulate page tile counts in the two independent priority distributions.
    fn histogram(
        &mut self,
        renderer: &FLumenCardRenderer,
        meshes: &[FLumenMeshCards],
        views: &[FLumenViewOrigin],
    ) -> Result<(), String> {
        let cards: Vec<_> = meshes.iter().flat_map(|mesh| &mesh.cards).collect();
        let count = renderer.page_table_size();
        self.history.resize(count, FCardPageUpdateData::default());
        self.tile_counts.clear();
        self.tile_widths.clear();
        self.packed.clear();
        self.packed
            .resize(count.div_ceil(GROUP_SIZE) * (GROUP_SIZE / 4), u32::MAX);
        for &id in &renderer.dirty_pages {
            if let Some(history) = self.history.get_mut(id) {
                *history = FCardPageUpdateData::default();
            }
        }
        for (id, slot) in renderer.page_owners.slots().iter().enumerate() {
            let Some(&(index, local)) = slot.as_ref() else {
                self.tile_counts.push(0);
                self.tile_widths.push(0);
                continue;
            };
            let card = cards
                .get(index)
                .ok_or_else(|| format!("Missing lighting card {index}"))?;
            let page = renderer
                .mip_for_page(index, id)
                .and_then(|mip| mip.entries().get(local))
                .ok_or_else(|| format!("Missing locked card {index} page {local}"))?;
            let history = self
                .history
                .get(id)
                .ok_or_else(|| format!("Unregistered lighting page {id}"))?;
            let Some([lo, hi]) = page.physical_rect() else {
                self.tile_counts.push(0);
                self.tile_widths.push(0);
                continue;
            };
            let tiles = (hi[0] - lo[0]) * (hi[1] - lo[1]) / (CARD_TILE_SIZE * CARD_TILE_SIZE);
            self.tile_counts.push(tiles);
            self.tile_widths.push((hi[0] - lo[0]) / CARD_TILE_SIZE);
            if tiles == 0 {
                continue;
            }
            let speed =
                if renderer.settings.lighting.feedback && renderer.prioritize_high_resolution(id) {
                    4.
                } else {
                    FCardPageBounds::new(card, page).update_speed(card, views, renderer.settings)
                };
            let priorities = history.priorities(renderer.lighting_frame_index(), speed);
            for (context, bucket) in self.contexts.iter_mut().zip(priorities) {
                context.histogram[bucket] += tiles;
            }
            let value = (priorities[0] | (priorities[1] << 4)) as u32;
            let shift = 8 * (id % 4);
            let word = &mut self.packed[id / 4];
            *word = (*word & !(255 << shift)) | (value << shift);
        }
        if self.tile_counts.len() != count {
            return Err(format!(
                "Scheduled {} of {count} pages",
                self.tile_counts.len()
            ));
        }
        Ok(())
    }

    /// Advance selected page histories in virtual dispatch order.
    pub fn build_update_lists(
        &mut self,
        renderer: &FLumenCardRenderer,
        meshes: &[FLumenMeshCards],
        views: &[FLumenViewOrigin],
        speed: f32,
        indirect_history_valid: bool,
    ) -> Result<(), String> {
        if views.is_empty() || !speed.is_finite() {
            return Err("Invalid surface lighting view parameters".into());
        }
        let lighting = renderer.settings.lighting;
        let factors = [
            lighting.direct_update_factor,
            lighting.indirect_update_factor,
        ];
        for (context, factor) in self.contexts.iter_mut().zip(factors) {
            if lighting.force_full_update {
                context.reset(renderer.atlas_size, 1., 1.);
            } else {
                context.reset(renderer.atlas_size, factor as f32, speed);
            }
            if renderer.settings.freeze {
                context.max_tiles = 0;
            }
        }
        self.histogram(renderer, meshes, views)
            .map_err(|e| format!("Build Lumen page histogram: {e}"))?;
        for context in &mut self.contexts {
            context.compute_max_update_bucket();
        }
        for (id, (&tiles, history)) in self.tile_counts.iter().zip(&mut self.history).enumerate() {
            if tiles == 0 {
                continue;
            }
            if !indirect_history_valid && !renderer.settings.update_frame_frozen() {
                history.last[1] = 0;
            }
            let byte = self.packed[id / 4] >> (8 * (id % 4));
            for (channel, context) in self.contexts.iter_mut().enumerate() {
                let bucket = (byte >> (4 * channel)) & 15;
                if context.allocate(id as u32, bucket, tiles)
                    && !renderer.settings.update_frame_frozen()
                {
                    history.last[channel] = renderer.lighting_frame_index();
                    history.temporal[channel] = history.temporal[channel].wrapping_add(1);
                }
            }
        }
        self.build_card_tiles()
            .map_err(|e| format!("Expand card lighting pages: {e}"))
    }

    /// Expand the selected pages in row-major order into packed card tile addresses.
    fn build_card_tiles(&mut self) -> Result<(), String> {
        for (context, output) in self
            .contexts
            .iter()
            .zip([&mut self.direct_tiles, &mut self.indirect_tiles])
        {
            output.clear();
            output.reserve(context.allocator[0] as usize);
            for &index in &context.pages {
                let page = index as usize;
                let width = self.tile_widths[page];
                let count = self.tile_counts[page];
                if index >= 0x0040_0000
                    || width == 0
                    || width > 16
                    || count > width * 16
                    || !count.is_multiple_of(width)
                {
                    return Err(format!(
                        "Cannot encode page {index} with {count} tiles at width {width}"
                    ));
                }
                for y in 0..count / width {
                    for x in 0..width {
                        output.push(index | (x << 24) | (y << 28));
                    }
                }
            }
        }
        Ok(())
    }

    /// Describe each packed lighting stream in rows and logical dwords.
    pub(super) fn ranges(&self, base: usize) -> [[usize; 2]; 10] {
        let [direct, indirect] = &self.contexts;
        let mut cursor = base;
        [
            self.history.len() * 4,
            2 * HISTOGRAM_SIZE,
            self.packed.len(),
            4,
            1,
            direct.pages.len(),
            1,
            indirect.pages.len(),
            self.direct_tiles.len(),
            self.indirect_tiles.len(),
        ]
        .map(|words| {
            let range = [cursor, words];
            cursor += words.div_ceil(4);
            range
        })
    }

    /// Count the aligned scene rows for both page lists.
    pub(super) fn row_count(&self) -> usize {
        let [row, words] = self.ranges(0)[9];
        row + words.div_ceil(4)
    }

    /// Pack immutable scheduling data alongside the corresponding page descriptors.
    pub(super) fn upload(&self, data: &mut FShaderParameters) {
        let mut emit = |words: &[u32]| {
            for values in words.chunks(4) {
                let row: [f32; 4] =
                    from_fn(|i| f32::from_bits(values.get(i).copied().unwrap_or(0)));
                data.push([row[0], row[1], row[2]], row[3]);
            }
        };
        for page in &self.history {
            emit(&page.words());
        }
        for channel in &self.contexts {
            emit(&channel.histogram);
        }
        emit(&self.packed);
        let [direct, indirect] = &self.contexts;
        emit(&[
            direct.allocator[0],
            direct.allocator[1],
            indirect.allocator[0],
            indirect.allocator[1],
        ]);
        for channel in &self.contexts {
            emit(&[channel.pages.len() as u32]);
            emit(&channel.pages);
        }
        emit(&self.direct_tiles);
        emit(&self.indirect_tiles);
    }
}
