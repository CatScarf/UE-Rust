use render_assets::mesh_card_representation::{FLumenCardBuildData, FMeshCardsBuildData};
use render_core::FShaderParameters;
use std::array::from_fn;
use std::collections::BTreeMap;
use ue_core::transform::FTransform;
use ue_engine::mesh::FStaticMeshBatch;

pub(super) const PHYSICAL_PAGE_SIZE: u32 = 128;
pub(super) const VIRTUAL_PAGE_SIZE: u32 = PHYSICAL_PAGE_SIZE - 1;
pub(super) const MIN_RES_LEVEL: u32 = 3;
const MAX_RES_LEVEL: u32 = 11;
const SUB_ALLOCATION_RES_LEVEL: u32 = 7;
const MAX_LOOKUP_CARDS: usize = 32;
type Vector = [f32; 3];
type Position = [f64; 3];

/// Evaluate a projection in the same component order as the card transform.
fn dot(a: Vector, b: Vector) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Recover the capture's left-handed horizontal axis.
fn cross([x, y, z]: Vector, [u, v, w]: Vector) -> Vector {
    [y * w - z * v, z * u - x * w, x * v - y * u]
}

/// Normalize an axis after orthogonalization.
fn normalize(axis: Vector) -> Vector {
    let inv = dot(axis, axis).sqrt().recip();
    axis.map(|v| v * inv)
}

/// Split a world coordinate at the GPU double-float boundary.
fn split(origin: Position) -> [Vector; 2] {
    let high = origin.map(|v| v as f32);
    [high, from_fn(|i| (origin[i] - f64::from(high[i])) as f32)]
}

/// Transpose a basis to match the shader's row-vector convention.
fn transpose(axes: [Vector; 3]) -> [Vector; 3] {
    from_fn(|i| axes.map(|axis| axis[i]))
}

/// Encode one signed canonical axis in three bits.
fn axis_index(axis: Vector) -> u32 {
    let k = if axis[0] != 0. {
        0
    } else if axis[1] != 0. {
        1
    } else {
        2
    };
    2 * k as u32 + u32::from(axis[k] > 0.)
}

#[derive(Debug, PartialEq, Eq)]
pub struct FLumenMipMapDesc {
    pub res_level: [u32; 2],
    pub size_in_pages: [u32; 2],
    pub resolution: [u32; 2],
    pub page_resolution: [u32; 2],
    pub sub_allocation: bool,
}

pub struct FLumenCard {
    pub world_origin: Position,
    pub world_axes: [Vector; 3],
    pub world_extent: Vector,
    pub mesh_origin: Vector,
    pub mesh_extent: Vector,
    pub axis_x_flipped: bool,
    pub direction: u8,
    mesh_axes: [Vector; 3],
    res_level_bias: [u32; 2],
}

impl FLumenCard {
    /// Reduce the shorter axis by the log of the rounded aspect ratio.
    fn compute_bias(aspect: f32) -> [u32; 2] {
        let ratio = if aspect >= 1. { aspect } else { 1. / aspect };
        let bias = (ratio.round() as u32)
            .ilog2()
            .min(MAX_RES_LEVEL - MIN_RES_LEVEL);
        if aspect >= 1. { [0, bias] } else { [bias, 0] }
    }

    /// Build the orthonormal capture frame without reflecting the vertical axis.
    fn world_axes(scaled: [Position; 3], lengths: Position) -> [Vector; 3] {
        let mut z = scaled[2].map(|v| (v / lengths[2]) as f32);
        let mut y = scaled[1].map(|v| (v / lengths[1]) as f32);
        let mut x = cross(z, y);
        let inv = dot(z, z).recip();
        let xz = dot(x, z) * inv;
        let yz = dot(y, z) * inv;
        x = from_fn(|i| x[i] - xz * z[i]);
        y = from_fn(|i| y[i] - yz * z[i]);
        x = normalize(x);
        y = normalize(y);
        z = normalize(z);
        [x, y, z]
    }

    /// Transform an axis-aligned build card into the scaled mesh and world frames.
    fn initialize(build: &FLumenCardBuildData, t: FTransform, scale: Vector) -> Self {
        let obb = build.obb;
        let mut mesh_axes = [obb.axis_x, obb.axis_y, obb.axis_z];
        let scaled = mesh_axes.map(|axis| {
            t.rotation
                .rotate(from_fn(|i| f64::from(axis[i]) * t.scale[i]))
        });
        let lengths = scaled.map(|v| v.iter().map(|x| x * x).sum::<f64>().sqrt());
        let world_axes = Self::world_axes(scaled, lengths);
        let axis_x_flipped = dot(scaled[0].map(|v| v as f32), world_axes[0]) < 0.;
        if axis_x_flipped {
            mesh_axes[0] = mesh_axes[0].map(|v| -v);
        }
        let mesh_origin = from_fn(|i| obb.origin[i] * scale[i]);
        let mut mesh_extent = [0.; 3];
        let mut world_extent = [0.; 3];
        for (i, axis) in mesh_axes.iter().enumerate() {
            let k = (axis_index(*axis) / 2) as usize;
            let extent = obb.extent[i] * scale[k];
            mesh_extent[k] = extent;
            world_extent[i] = extent;
        }
        world_extent[2] = world_extent[2].max(1.);
        Self {
            world_origin: t.position(obb.origin.map(f64::from)),
            world_axes,
            world_extent,
            mesh_origin,
            mesh_extent,
            axis_x_flipped,
            mesh_axes,
            direction: build.axis_aligned_direction_index,
            res_level_bias: Self::compute_bias(world_extent[0] / world_extent[1]),
        }
    }

    /// Distinguish physical suballocations from full pages with a half-texel border.
    pub fn mip_map_desc(&self, level: u32) -> Option<FLumenMipMapDesc> {
        if !(MIN_RES_LEVEL..=MAX_RES_LEVEL).contains(&level) {
            return None;
        }
        let mut res_level = self.res_level_bias.map(|bias| {
            level
                .saturating_sub(bias)
                .clamp(MIN_RES_LEVEL, MAX_RES_LEVEL)
        });
        let sub_allocation = res_level.iter().all(|&v| v <= SUB_ALLOCATION_RES_LEVEL);
        let (size_in_pages, resolution, page_resolution) = if sub_allocation {
            let size = res_level.map(|v| 1 << v);
            ([1; 2], size, size)
        } else {
            res_level = res_level.map(|v| v.max(SUB_ALLOCATION_RES_LEVEL));
            let pages = res_level.map(|v| 1 << (v - SUB_ALLOCATION_RES_LEVEL));
            (
                pages,
                pages.map(|n| n * VIRTUAL_PAGE_SIZE),
                [PHYSICAL_PAGE_SIZE; 2],
            )
        };
        Some(FLumenMipMapDesc {
            res_level,
            size_in_pages,
            resolution,
            page_resolution,
            sub_allocation,
        })
    }

    /// Encode the locked page range while keeping uncaptured cards invisible.
    fn upload(
        &self,
        data: &mut FShaderParameters,
        channels: u32,
        mip: Option<&crate::lumen_scene::FLumenSurfaceMipMap>,
    ) {
        let [high, low] = split(self.world_origin);
        let [x, y] = self.res_level_bias;
        let flags = x
            | (y << 8)
            | (u32::from(self.direction) << 16)
            | ((channels & 15) << 20)
            | (u32::from(mip.is_some()) << 24);
        data.push(high, f32::from_bits(flags));
        for (axis, remainder) in transpose(self.world_axes).into_iter().zip(low) {
            data.push(axis, remainder);
        }
        let (range, average) =
            mip.map_or(([0, 0], 100.), |level| level.card_data(self.world_extent));
        let [size, start] = range.map(f32::from_bits);
        data.push([size, start, size], start);
        let [u, v, w] = transpose(self.mesh_axes).map(axis_index);
        data.push(self.mesh_origin, f32::from_bits(u | (v << 3) | (w << 6)));
        data.push(self.mesh_extent, average);
    }
}

pub struct FLumenMeshCards {
    pub cards: Vec<FLumenCard>,
    pub card_lookup: [u32; 6],
    pub mostly_two_sided: bool,
    origin: Position,
    world_to_local: [Vector; 3],
}

impl FLumenMeshCards {
    /// Exclude degenerate or sheared primitive matrices from surface capture.
    fn orthogonal_basis(t: FTransform) -> Option<[Vector; 3]> {
        if t.scale.iter().any(|s| !s.is_finite() || s.abs() < 1e-4) {
            return None;
        }
        let mut axes = [[0.; 3]; 3];
        for (i, axis) in axes.iter_mut().enumerate() {
            let mut unit = [0.; 3];
            unit[i] = t.scale[i].signum();
            let rotated = t.rotation.rotate(unit);
            let length = rotated.iter().map(|v| v * v).sum::<f64>().sqrt();
            if !length.is_finite() || length < 1e-4 {
                return None;
            }
            *axis = rotated.map(|v| v / length);
        }
        for (a, b) in [(0, 1), (0, 2), (1, 2)] {
            let cosine = (0..3).map(|i| axes[a][i] * axes[b][i]).sum::<f64>();
            if cosine.abs() >= 1e-4 {
                return None;
            }
        }
        Some(transpose(axes.map(|axis| axis.map(|v| v as f32))))
    }

    /// Apply group and face area culling before assigning the 32 local lookup bits.
    pub fn initialize(
        build: &FMeshCardsBuildData,
        t: FTransform,
        emissive_light_source: bool,
    ) -> Option<Self> {
        let scale = t.scale.map(|v| v.abs() as f32);
        let [min, max] = build.bounds;
        let [x, y, z]: Vector = from_fn(|i| (max[i] - min[i]) * scale[i]);
        let minimum = 10. * 10. * if emissive_light_source { 0.2 } else { 1. };
        if (x * y).max(y * z).max(x * z) <= minimum {
            return None;
        }
        let world_to_local = Self::orthogonal_basis(t)?;
        let mut cards = Vec::new();
        let mut card_lookup = [0; 6];
        for source in &build.card_build_data {
            let obb = source.obb;
            let width = 2. * obb.extent[0] * dot(obb.axis_x, scale).abs();
            let height = 2. * obb.extent[1] * dot(obb.axis_y, scale).abs();
            if width * height <= minimum {
                continue;
            }
            let direction = usize::from(source.axis_aligned_direction_index);
            *card_lookup.get_mut(direction)? |= 1u32 << cards.len();
            cards.push(FLumenCard::initialize(source, t, scale));
            if cards.len() == MAX_LOOKUP_CARDS {
                break;
            }
        }
        if cards.is_empty() {
            return None;
        }
        Some(Self {
            cards,
            card_lookup,
            mostly_two_sided: build.mostly_two_sided,
            origin: t.translation,
            world_to_local,
        })
    }

    /// Subtract the large world origin before converting the view point to mesh space.
    pub fn local_position(&self, point: Position) -> Vector {
        let offset = from_fn(|i| (point[i] - self.origin[i]) as f32);
        transpose(self.world_to_local).map(|axis| dot(axis, offset))
    }

    /// Select front-facing cards and reject hits outside their scaled mesh bounds.
    pub fn candidate_mask(&self, point: Position, normal: Vector, bias: f32) -> u32 {
        let axes = transpose(self.world_to_local);
        let local = self.local_position(point);
        let mut mask = 0;
        for (i, axis) in axes.iter().enumerate() {
            let component = dot(*axis, normal);
            if component * component > 0. {
                mask |= self.card_lookup[2 * i + usize::from(component >= 0.)];
            }
        }
        let padding = 0.5 * (bias + if self.mostly_two_sided { 50. } else { 0. });
        let mut selected = 0;
        while mask != 0 {
            let bit = mask.trailing_zeros();
            mask &= mask - 1;
            let card = &self.cards[bit as usize];
            if (0..3)
                .all(|i| (local[i] - card.mesh_origin[i]).abs() <= card.mesh_extent[i] + padding)
            {
                selected |= 1 << bit;
            }
        }
        selected
    }

    /// Pack the six mesh rows with split world origin and directional lookup masks.
    fn upload(&self, data: &mut FShaderParameters, first: u32) {
        let [high, low] = split(self.origin);
        data.push(high, 0.);
        for (rotation, remainder) in self.world_to_local.into_iter().zip(low) {
            data.push(rotation, remainder);
        }
        let [a, b, c, d, e, f] = self.card_lookup;
        let count = self.cards.len() as u32 | (u32::from(self.mostly_two_sided) << 17);
        data.push([first, count, a].map(f32::from_bits), f32::from_bits(b));
        data.push([c, d, e].map(f32::from_bits), f32::from_bits(f));
    }
}

#[derive(Clone, Copy, PartialEq)]
struct FPrimitiveCardKey {
    mesh: u64,
    revision: u64,
    two_sided: bool,
}

impl FPrimitiveCardKey {
    /// Invalidate material hit flags independently of transformed geometry.
    fn new(batch: FStaticMeshBatch<'_>) -> Self {
        Self {
            mesh: batch.mesh.render_id(),
            revision: batch.mesh.position_revision(),
            two_sided: batch.resource().is_some_and(|material| material.two_sided),
        }
    }
}

#[derive(Clone, Copy)]
struct FPrimitiveCardReference {
    first_instance: u32,
    two_sided: bool,
}

impl FPrimitiveCardReference {
    const INSTANCE_MASK: u32 = (1 << 30) - 1;

    /// Reserve the same two-sided flag bit used by the inline hit group metadata.
    fn new(index: u32, batch: FStaticMeshBatch<'_>) -> Result<Self, String> {
        if index > Self::INSTANCE_MASK {
            return Err(format!(
                "Card instance base {index} exceeds packed reference range"
            ));
        }
        Ok(Self {
            first_instance: index,
            two_sided: batch.resource().is_some_and(|m| m.two_sided),
        })
    }

    /// Pack only for the GPU stream, preserving the full source offset in CPU storage.
    fn word(self) -> u32 {
        self.first_instance | (u32::from(self.two_sided) << 30)
    }
}

#[derive(Default)]
pub(super) struct FLumenSceneData {
    instances: Vec<FLumenMeshCards>,
    primitive_indices: Vec<Option<FPrimitiveCardReference>>,
    instance_indices: Vec<u32>,
    card_count: usize,
}

impl FLumenSceneData {
    /// Deduplicate the material sections of a single mesh while retaining draw order.
    pub fn collect<'a>(
        draws: impl Iterator<Item = Option<FStaticMeshBatch<'a>>>,
    ) -> Result<Self, String> {
        let mut scene = Self::default();
        let mut indices = BTreeMap::new();
        for draw in draws {
            let Some(batch) = draw.filter(|b| !b.is_empty() && !b.is_transient()) else {
                scene.primitive_indices.push(None);
                continue;
            };
            let mesh = batch.mesh;
            let entry = indices.entry(mesh.render_id());
            let index = match entry {
                std::collections::btree_map::Entry::Occupied(slot) => *slot.get(),
                std::collections::btree_map::Entry::Vacant(slot) => {
                    let offset = u32::try_from(scene.instance_indices.len())
                        .map_err(|e| format!("Lumen instance offset: {e}"))?;
                    for source in mesh.mesh_cards() {
                        let (asset, t) =
                            source.map_err(|e| format!("Collect mesh card source: {e}"))?;
                        let index = if let Some(instance) =
                            FLumenMeshCards::initialize(&asset.mesh_cards_build_data, t, false)
                        {
                            let index = u32::try_from(scene.instances.len())
                                .map_err(|e| format!("Mesh card index overflow: {e}"))?;
                            scene.card_count += instance.cards.len();
                            scene.instances.push(instance);
                            index
                        } else {
                            u32::MAX
                        };
                        scene.instance_indices.push(index);
                    }
                    *slot.insert(offset)
                }
            };
            let reference = FPrimitiveCardReference::new(index, batch)
                .map_err(|e| format!("Bind Lumen hit group: {e}"))?;
            scene.primitive_indices.push(Some(reference));
        }
        Ok(scene)
    }
}

/// Keep projection data and locked page mappings with the rendering view.
pub(crate) struct FLumenSceneFrameTemporaries {
    ids: Vec<Option<FPrimitiveCardKey>>,
    origin: Vector,
    detail: f32,
    radiosity: rhi::FRHIRadiosityParameters,
    scene: FLumenSceneData,
    renderer: crate::lumen_scene_rendering::FLumenCardRenderer,
    lighting: crate::lumen_scene_lighting::FLumenSceneLighting,
}

impl FLumenSceneFrameTemporaries {
    /// Reuse the capture plan for an unchanged view and primitive stream.
    pub fn prepare<'a, 'b>(
        state: &'a mut Option<Self>,
        draws: impl Iterator<Item = Option<FStaticMeshBatch<'b>>> + Clone,
        view: &ue_engine::FSceneView,
    ) -> Result<&'a Self, String> {
        let origin = view.origin;
        let detail = view.post_process.lumen_scene_detail;
        let radiosity = crate::lumen_radiosity::parameters(view);
        let ids = draws.clone().map(|draw| {
            draw.filter(|b| !b.is_empty() && !b.is_transient())
                .map(FPrimitiveCardKey::new)
        });
        let reuse = state.as_ref().is_some_and(|cache| {
            cache.origin == origin
                && cache.detail == detail
                && cache.radiosity == radiosity
                && cache.ids.iter().copied().eq(ids.clone())
        });
        if reuse && let Some(cache) = state.as_mut() {
            cache
                .renderer
                .advance(&cache.scene.instances)
                .map_err(|e| format!("Advance locked Lumen pages: {e}"))?;
        } else {
            let pending = draws
                .clone()
                .flatten()
                .filter(|b| !b.is_empty() && !b.is_transient())
                .map(|b| b.mesh);
            ue_engine::mesh::FStaticMeshInstance::prepare_mesh_cards(pending)
                .map_err(|e| format!("Prepare surface cache assets: {e}"))?;
            let scene = FLumenSceneData::collect(draws)
                .map_err(|e| format!("Build static Lumen scene: {e}"))?;
            let renderer = crate::lumen_scene_rendering::FLumenCardRenderer::first_capture(
                &scene.instances,
                &[origin.map(f64::from)],
                30000.,
                detail,
                1.,
            )
            .map_err(|e| format!("Prepare near-field captures: {e}"))?;
            *state = Some(Self {
                ids: ids.collect(),
                origin,
                detail,
                radiosity,
                scene,
                renderer,
                lighting: Default::default(),
            });
        }
        let cache = state
            .as_mut()
            .ok_or_else(|| "Lumen view cache was not initialized".to_owned())?;
        let camera = crate::lumen_scene_lighting::FLumenViewOrigin::new(view);
        cache
            .lighting
            .build_update_lists(
                &cache.renderer,
                &cache.scene.instances,
                &[camera],
                view.post_process.lumen_scene_lighting_update_speed,
                reuse && cache.renderer.frame > 2,
            )
            .map_err(|e| format!("Schedule surface lighting: {e}"))?;
        Ok(cache)
    }

    /// Match page owners to the original primitive IDs after resident draw sorting.
    pub fn capture(
        &self,
        pass: &rhi::FRHIBasePass,
        base: usize,
        diffuse_color_boost: f32,
    ) -> Result<rhi::FRHICardCapture, String> {
        let mut sections = vec![Vec::new(); self.scene.instances.len()];
        for (i, section) in pass.sections.iter().enumerate() {
            if section.card_shader.is_none() {
                continue;
            }
            let Some(primitive) = section.primitive.checked_sub(1) else {
                continue;
            };
            let id = *self
                .scene
                .primitive_indices
                .get(primitive as usize)
                .ok_or_else(|| format!("No Lumen primitive {primitive} for section {i}"))?;
            let Some(reference) = id else {
                continue;
            };
            for span in &section.card_ranges {
                let offset = (reference.first_instance as usize)
                    .checked_add(span.instance)
                    .ok_or("Lumen source offset overflow")?;
                let &mesh = self.scene.instance_indices.get(offset).ok_or_else(|| {
                    format!(
                        "No card instance {} for primitive {primitive}",
                        span.instance
                    )
                })?;
                if let Some(group) = sections.get_mut(mesh as usize) {
                    group.push(rhi::FRHICardDraw {
                        section: i,
                        first: span.first,
                        count: span.count,
                    });
                }
            }
        }
        let owners: Vec<_> = self
            .scene
            .instances
            .iter()
            .enumerate()
            .flat_map(|(index, mesh)| std::iter::repeat_n(index, mesh.cards.len()))
            .collect();
        let mut pages = Vec::with_capacity(self.renderer.pages.len());
        for page in &self.renderer.pages {
            let owner = *owners
                .get(page.card_index)
                .ok_or_else(|| format!("Card {} has no owner", page.card_index))?;
            if !sections[owner].is_empty() {
                pages.push(page.draw(pass, &sections[owner]));
            }
        }
        let instance_start = base + self.scene.primitive_indices.len().div_ceil(4);
        let mesh_start = instance_start + self.scene.instance_indices.len().div_ceil(4);
        let card_start = mesh_start + 6 * self.scene.instances.len();
        let page_start = card_start + 7 * self.scene.card_count;
        let count = self.renderer.resident_pages();
        Ok(rhi::FRHICardCapture {
            radiosity: self.radiosity,
            diffuse_color_boost: diffuse_color_boost.max(1.).recip(),
            lighting: self
                .lighting
                .ranges(page_start + 4 * count + count.div_ceil(2)),
            card_data: [card_start, 7 * self.scene.card_count],
            mesh_data: [mesh_start, 6 * self.scene.instances.len()],
            page_table: [page_start + 4 * count, 2 * count],
            primitive_map: [base, self.scene.primitive_indices.len()],
            instance_map: [instance_start, self.scene.instance_indices.len()],
            reset: self.renderer.frame == 1,
            size: self.renderer.capture_size,
            atlas_size: self.renderer.atlas_size,
            pages,
        })
    }

    /// Report scheduled work separately from submitted raster draws.
    pub fn planned_pages(&self) -> usize {
        self.renderer.pages.len()
    }

    /// Reserve primitive indirection, card tables, page rows and paired sampling entries.
    pub fn row_count(&self) -> usize {
        let pages = self.renderer.resident_pages();
        self.scene.primitive_indices.len().div_ceil(4)
            + self.scene.instance_indices.len().div_ceil(4)
            + self.scene.instances.len() * 6
            + self.scene.card_count * 7
            + pages * 4
            + pages.div_ceil(2)
            + self.lighting.row_count()
    }

    /// Emit physical page descriptors and packed sample addresses in virtual order.
    fn upload_pages(&self, data: &mut FShaderParameters) {
        let mut pair: Option<[f32; 2]> = None;
        for &index in &self.renderer.allocation_order {
            if let Some(mip) = &self.renderer.locked_mips[index] {
                for row in mip.card_page_data(index as u32, self.renderer.atlas_size) {
                    data.append_vectors(&row);
                }
            }
        }
        for mip in self
            .renderer
            .allocation_order
            .iter()
            .filter_map(|&i| self.renderer.locked_mips[i].as_ref())
        {
            for entry in mip.entries() {
                let address = entry
                    .sample
                    .map(|v| v.gpu_data())
                    .unwrap_or([0; 2])
                    .map(f32::from_bits);
                if let Some([x, y]) = pair.take() {
                    data.push([x, y, address[0]], address[1]);
                } else {
                    pair = Some(address);
                }
            }
        }
        if let Some([x, y]) = pair {
            data.push([x, y, 0.], 0.);
        }
    }

    /// Append SRV payloads after geometry and verify their exact logical length.
    pub fn upload(&self, data: &mut FShaderParameters) -> Result<(), String> {
        let initial = data.bytes().len();
        let scene = &self.scene;
        for group in scene.primitive_indices.chunks(4) {
            let values: [f32; 4] = from_fn(|i| {
                let word = group
                    .get(i)
                    .copied()
                    .flatten()
                    .map_or(u32::MAX, FPrimitiveCardReference::word);
                f32::from_bits(word)
            });
            data.push([values[0], values[1], values[2]], values[3]);
        }
        for indices in scene.instance_indices.chunks(4) {
            let values: [f32; 4] =
                from_fn(|i| f32::from_bits(indices.get(i).copied().unwrap_or(u32::MAX)));
            data.push([values[0], values[1], values[2]], values[3]);
        }
        let mut first = 0;
        for instance in &scene.instances {
            instance.upload(data, first);
            first += instance.cards.len() as u32;
        }
        for (card, mip) in scene
            .instances
            .iter()
            .flat_map(|m| &m.cards)
            .zip(&self.renderer.locked_mips)
        {
            card.upload(data, 1, mip.as_ref());
        }
        self.upload_pages(data);
        self.lighting.upload(data);
        let actual = data.bytes().len() - initial;
        if actual != self.row_count() * 16 {
            return Err(format!(
                "Lumen table size {actual} disagrees with {} float4 rows",
                self.row_count()
            ));
        }
        Ok(())
    }
}
