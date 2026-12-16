use render_assets::mesh_card_representation::{FLumenCardBuildData, FMeshCardsBuildData};
use render_core::FShaderParameters;
use std::array::from_fn;
use std::collections::BTreeMap;
use ue_core::transform::FTransform;
use ue_engine::mesh::FStaticMeshBatch;

pub(super) const PHYSICAL_PAGE_SIZE: u32 = 128;
pub(super) const VIRTUAL_PAGE_SIZE: u32 = PHYSICAL_PAGE_SIZE - 1;
pub(super) const MIN_RES_LEVEL: u32 = 3;
pub(super) const MAX_RES_LEVEL: u32 = 11;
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

/// Identify compatible projections within one Nanite resource and shading bin set.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct FLumenCardId {
    pub custom_id: u32,
    pub direction: u8,
    pub res_level_bias: [u32; 2],
}

pub struct FLumenCard {
    pub(super) sharing_id: Option<FLumenCardId>,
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
            sharing_id: None,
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
        high_mip: Option<&crate::lumen_scene::FLumenSurfaceMipMap>,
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
        let [high_size, high_start] = high_mip
            .map_or(range, |level| level.card_data(self.world_extent).0)
            .map(f32::from_bits);
        data.push([size, start, high_size], high_start);
        let [u, v, w] = transpose(self.mesh_axes).map(axis_index);
        data.push(self.mesh_origin, f32::from_bits(u | (v << 3) | (w << 6)));
        data.push(self.mesh_extent, average);
    }
}

/// Apply the smaller primitive and card area threshold to emissive sources.
pub(super) fn min_surface_area(emissive: bool) -> f32 {
    10. * 10. * if emissive { 0.2 } else { 1. }
}

pub struct FLumenMeshCards {
    pub(super) active: bool,
    lighting_channel_mask: u8,
    pub(super) emissive_light_source: bool,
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
        let minimum = min_surface_area(emissive_light_source);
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
            active: true,
            lighting_channel_mask: ue_engine::engine_types::FLightingChannels::default().mask(),
            emissive_light_source,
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

struct FLumenPrimitiveGroup {
    lighting_channel_mask: u8,
    info: crate::lumen_scene::FLumenPrimitiveGroupCullingInfo,
    draw: usize,
    instance: usize,
    slot: usize,
    mesh_cards: Option<u32>,
    first_card: usize,
    surface_cache_revision: u64,
    valid: bool,
}

struct FInstanceRange {
    groups: std::ops::Range<usize>,
    bounds: crate::lumen_scene::FLumenPrimitiveGroupCullingInfo,
    visible: bool,
    visit: bool,
}

#[derive(Default)]
pub(super) struct FLumenSceneData {
    groups: Vec<FLumenPrimitiveGroup>,
    single_groups: Vec<usize>,
    instance_ranges: Vec<FInstanceRange>,
    sharing_resources: BTreeMap<(std::sync::Arc<str>, Vec<String>), u32>,
    additions: crate::lumen_scene_rendering::FLumenSurfaceCacheCullPrimitivesTask,
    instances: Vec<FLumenMeshCards>,
    primitive_indices: Vec<Option<FPrimitiveCardReference>>,
    instance_indices: Vec<u32>,
    card_count: usize,
}

impl FLumenSceneData {
    /// Deduplicate the material sections of a single mesh while retaining draw order.
    pub fn collect<'a>(
        draws: impl Iterator<Item = Option<FStaticMeshBatch<'a>>> + Clone,
        task: &crate::lumen_scene_rendering::FLumenSurfaceCacheUpdateMeshCardsTask,
        origins: &[[f64; 3]],
        hardware_ray_tracing: bool,
    ) -> Result<Self, String> {
        let mut scene = Self::default();
        let mut indices = BTreeMap::new();
        for (draw_index, draw) in draws.clone().enumerate() {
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
                    let tracing = ue_engine::primitive_scene_proxy::FLumenPrimitiveTracing {
                        hardware_ray_tracing,
                        ray_tracing_allowed: hardware_ray_tracing,
                        has_ray_tracing_representation: !batch.is_empty() && !batch.is_transient(),
                        ..Default::default()
                    };
                    scene.collect_component_groups(mesh, draw_index, tracing);
                    *slot.insert(offset)
                }
            };
            let reference = FPrimitiveCardReference::new(index, batch)
                .map_err(|e| format!("Bind Lumen hit group: {e}"))?;
            scene.primitive_indices.push(Some(reference));
        }
        if task.tile_capture_limit() > 0 {
            scene.update_surface_cache_primitives(task, origins);
            scene
                .add_mesh_cards(draws, task)
                .map_err(|e| format!("Populate initial Lumen scene: {e}"))?;
        }
        Ok(scene)
    }

    /// Observe each component revision once even when the mesh submits many sections.
    fn invalidate_surface_cache_for_primitives<'a>(
        &mut self,
        draws: impl Iterator<Item = Option<FStaticMeshBatch<'a>>>,
        renderer: &mut crate::lumen_scene_rendering::FLumenCardRenderer,
    ) -> Result<(), String> {
        let mut groups = self.groups.iter_mut().peekable();
        for (draw_index, draw) in draws.enumerate() {
            while let Some(group) = groups.next_if(|entry| entry.draw == draw_index) {
                let mesh = draw
                    .ok_or_else(|| format!("Missing primitive for draw {draw_index}"))?
                    .mesh;
                let revision = mesh.surface_cache_revision();
                if revision == group.surface_cache_revision {
                    continue;
                }
                if let Some(index) = group.mesh_cards {
                    let cards = &mut self.instances[index as usize].cards;
                    let span = group.first_card..group.first_card + cards.len();
                    renderer
                        .invalidate_surface_cache(span.clone())
                        .map_err(|e| format!("Invalidate mesh cards {index}: {e}"))?;
                    // The previous shading bins no longer describe these materials.
                    for (card_index, card) in span.zip(cards) {
                        if card.sharing_id.take().is_some() {
                            renderer.retire_shared_material(card_index);
                        }
                    }
                }
                group.surface_cache_revision = revision;
            }
        }
        if let Some(group) = groups.next() {
            return Err(format!("Missing cached draw {}", group.draw));
        }
        Ok(())
    }

    /// Keep instance lookup in draw order while scheduling primitive and instance work separately.
    fn collect_component_groups(
        &mut self,
        mesh: &ue_engine::mesh::FStaticMeshInstance,
        draw: usize,
        tracing: ue_engine::primitive_scene_proxy::FLumenPrimitiveTracing,
    ) {
        use crate::lumen_scene::FLumenPrimitiveGroupCullingInfo as CullingInfo;
        let mut sources = mesh.mesh_card_bounds().zip(mesh.mesh_card_proxies());
        for component in mesh.mesh_card_components() {
            let first = self.groups.len();
            let multiple = component.len() > 1;
            let mut eligible = false;
            for (instance, ((bounds, transform), (proxy, opaque))) in
                component.zip(sources.by_ref())
            {
                let slot = self.instance_indices.len();
                self.instance_indices.push(u32::MAX);
                if !opaque || !proxy.visible_in_lumen_scene(tracing) {
                    continue;
                }
                eligible |= CullingInfo::track_primitive_instance(
                    bounds,
                    transform,
                    proxy.emissive_light_source,
                );
                let info = CullingInfo::instance_bounds(
                    bounds,
                    proxy.bounds_scale,
                    transform,
                    proxy.emissive_light_source,
                );
                self.groups.push(FLumenPrimitiveGroup {
                    lighting_channel_mask: proxy.lighting_channel_mask,
                    info,
                    draw,
                    instance,
                    slot,
                    mesh_cards: None,
                    first_card: 0,
                    surface_cache_revision: mesh.surface_cache_revision(),
                    valid: true,
                });
            }
            if !eligible {
                self.groups.truncate(first);
            } else if multiple {
                let mut bounds = self.groups[first].info;
                for group in &self.groups[first + 1..] {
                    bounds.include_instance(&group.info);
                }
                self.instance_ranges.push(FInstanceRange {
                    groups: first..self.groups.len(),
                    bounds,
                    visible: false,
                    visit: false,
                });
            } else {
                self.single_groups.push(first);
            }
        }
    }

    /// Keep dormant mesh records for re-entry but drop their shader lookup and locked pages.
    fn update_surface_cache_primitives(
        &mut self,
        task: &crate::lumen_scene_rendering::FLumenSurfaceCacheUpdateMeshCardsTask,
        origins: &[[f64; 3]],
    ) -> bool {
        self.additions = Default::default();
        let mut removed = 0;
        for range in &mut self.instance_ranges {
            let previous = range.visible;
            range.visible = task.instance_range_visible(&range.bounds, origins);
            range.visit = previous || range.visible;
        }
        let members = self
            .instance_ranges
            .iter()
            .filter(|range| range.visit)
            .flat_map(|range| range.groups.clone());
        for index in self.single_groups.iter().copied().chain(members) {
            let group = &self.groups[index];
            if !group.valid {
                continue;
            }
            let visible = self.instance_indices[group.slot] != u32::MAX;
            if let Some(distance) = task.primitive_distance_squared(&group.info, origins, visible) {
                if !visible {
                    self.additions
                        .add(index, group.draw, group.instance, distance);
                }
            } else if visible && removed < task.settings.removes_per_frame {
                let old = std::mem::replace(&mut self.instance_indices[group.slot], u32::MAX);
                self.instances[old as usize].active = false;
                removed += 1;
            }
        }
        if removed == task.settings.removes_per_frame {
            for range in &mut self.instance_ranges {
                if range.visit && !range.visible {
                    range.visible = self.groups[range.groups.clone()]
                        .iter()
                        .any(|group| self.instance_indices[group.slot] != u32::MAX);
                }
            }
        }
        removed != 0 || self.additions.has_requests()
    }

    /// Resolve only admitted primitives while keeping ray instance IDs stable.
    fn add_mesh_cards<'a>(
        &mut self,
        draws: impl Iterator<Item = Option<FStaticMeshBatch<'a>>>,
        task: &crate::lumen_scene_rendering::FLumenSurfaceCacheUpdateMeshCardsTask,
    ) -> Result<(), String> {
        let selected = self.additions.select(task.captures_per_frame());
        if selected.is_empty() {
            return Ok(());
        }
        let meshes: Vec<_> = draws.map(|b| b.map(|batch| batch.mesh)).collect();
        let mut builds = Vec::with_capacity(selected.len());
        for add in &selected {
            let mesh = meshes
                .get(add.draw)
                .copied()
                .flatten()
                .ok_or_else(|| format!("Missing mesh for card draw {}", add.draw))?;
            builds.push((mesh, add.instance));
        }
        ue_engine::mesh::FStaticMeshInstance::prepare_mesh_cards(builds.iter().copied())
            .map_err(|e| format!("Prepare selected card assets: {e}"))?;
        for (add, (mesh, instance)) in selected.into_iter().zip(builds) {
            let group = &mut self.groups[add.primitive_group_index];
            if let Some(existing) = group.mesh_cards {
                self.instances[existing as usize].active = true;
                self.instance_indices[group.slot] = existing;
                continue;
            }
            let (source, transform) = mesh
                .mesh_cards(instance)
                .map_err(|e| format!("Load group {}: {e}", add.primitive_group_index))?;
            if let Some(mut cards) = FLumenMeshCards::initialize(
                &source.mesh_cards_build_data,
                transform,
                group.info.emissive_light_source,
            ) {
                cards.lighting_channel_mask = group.lighting_channel_mask;
                if task.settings.allow_card_sharing
                    && let Some(key) = mesh.lumen_card_sharing_key(instance)
                {
                    let next = u32::try_from(self.sharing_resources.len())
                        .map_err(|e| format!("Count card sharing resources: {e}"))?;
                    let custom_id = *self.sharing_resources.entry(key).or_insert(next);
                    for card in &mut cards.cards {
                        card.sharing_id = Some(FLumenCardId {
                            custom_id,
                            direction: card.direction,
                            res_level_bias: card.res_level_bias,
                        });
                    }
                }
                let index = u32::try_from(self.instances.len())
                    .map_err(|e| format!("Lumen mesh card index: {e}"))?;
                group.first_card = self.card_count;
                group.surface_cache_revision = mesh.surface_cache_revision();
                group.mesh_cards = Some(index);
                self.instance_indices[group.slot] = index;
                self.card_count += cards.cards.len();
                self.instances.push(cards);
            } else {
                group.valid = false;
            }
        }
        Ok(())
    }
}

/// Keep projection data and locked page mappings with the rendering view.
pub(crate) struct FLumenSceneFrameTemporaries {
    packed_cards: FShaderParameters,
    packed_page_table: FShaderParameters,
    previous_cards: std::sync::Arc<[u8]>,
    previous_page_table: std::sync::Arc<[u8]>,
    ids: Vec<Option<FPrimitiveCardKey>>,
    card_view: crate::global_distance_field::FLumenSceneView,
    detail: f32,
    parallel: bool,
    radiosity: rhi::FRHIRadiosityParameters,
    surface_cache: ue_engine::scalability::FSurfaceCacheSettings,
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
        surface_cache: ue_engine::scalability::FSurfaceCacheSettings,
        card_view: crate::global_distance_field::FLumenSceneView,
    ) -> Result<&'a Self, String> {
        let detail = view.post_process.lumen_scene_detail.clamp(0.125, 8.);
        let radiosity = crate::lumen_radiosity::parameters(view, surface_cache.lighting);
        let ids = draws.clone().map(|draw| {
            draw.filter(|b| !b.is_empty() && !b.is_transient())
                .map(FPrimitiveCardKey::new)
        });
        let reuse = state.as_ref().is_some_and(|cache| {
            cache.surface_cache.retains_pages(surface_cache)
                && cache.parallel == view.parallel
                && cache.radiosity.compatible_atlas(radiosity)
                && cache.ids.iter().copied().eq(ids.clone())
        });
        let origins = [card_view.origin];
        let task =
            crate::lumen_scene_rendering::FLumenSurfaceCacheUpdateMeshCardsTask::from_settings(
                card_view.max_card_distance,
                detail,
                1.,
                view.parallel,
                surface_cache,
            );
        if reuse && let Some(cache) = state.as_mut() {
            if task.tile_capture_limit() > 0 {
                cache
                    .scene
                    .invalidate_surface_cache_for_primitives(draws.clone(), &mut cache.renderer)
                    .map_err(|e| format!("Update surface material revisions: {e}"))?;
            }
            let moved = cache.card_view != card_view || cache.detail != detail;
            let settings_changed = cache.surface_cache != surface_cache;
            cache.radiosity = radiosity;
            cache.surface_cache = surface_cache;
            let changed = if task.tile_capture_limit() > 0 {
                let changed = cache.scene.update_surface_cache_primitives(&task, &origins);
                cache
                    .scene
                    .add_mesh_cards(draws, &task)
                    .map_err(|e| format!("Advance primitive admission: {e}"))?;
                changed
            } else {
                false
            };
            if moved || changed || settings_changed {
                cache
                    .renderer
                    .advance_view(&cache.scene.instances, &origins, &task)
                    .map_err(|e| format!("Reevaluate Lumen pages: {e}"))?;
            } else {
                cache
                    .renderer
                    .advance(&cache.scene.instances)
                    .map_err(|e| format!("Advance locked Lumen pages: {e}"))?;
            }
            cache.card_view = card_view;
            cache.detail = detail;
        } else {
            let scene = FLumenSceneData::collect(
                draws,
                &task,
                &origins,
                view.post_process.lumen_hardware_ray_tracing,
            )
            .map_err(|e| format!("Build static Lumen scene: {e}"))?;
            let renderer = crate::lumen_scene_rendering::FLumenCardRenderer::capture_with_task(
                &scene.instances,
                &origins,
                &task,
                1.,
            )
            .map_err(|e| format!("Prepare near-field captures: {e}"))?;
            *state = Some(Self {
                ids: ids.collect(),
                card_view,
                detail,
                radiosity,
                surface_cache,
                parallel: view.parallel,
                scene,
                renderer,
                packed_cards: Default::default(),
                packed_page_table: Default::default(),
                previous_cards: Default::default(),
                previous_page_table: Default::default(),
                lighting: Default::default(),
            });
        }
        let cache = state
            .as_mut()
            .ok_or_else(|| "Lumen view cache was not initialized".to_owned())?;
        cache
            .encode_page_addresses()
            .map_err(|e| format!("Encode Lumen surface addresses: {e}"))?;
        let camera = crate::lumen_scene_lighting::FLumenViewOrigin::new(view);
        cache
            .lighting
            .build_update_lists(
                &cache.renderer,
                &cache.scene.instances,
                &[camera],
                view.post_process.lumen_scene_lighting_update_speed,
                reuse && cache.radiosity.enabled && cache.renderer.frame > 2,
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
        let mut pages = Vec::with_capacity(self.renderer.pages.len());
        if !self.renderer.pages.is_empty() {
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
            for page in &self.renderer.pages {
                let owner = *owners
                    .get(page.card_index)
                    .ok_or_else(|| format!("Card {} has no owner", page.card_index))?;
                pages.push(page.draw(pass, &sections[owner]));
            }
        }
        let instance_start = base + self.scene.primitive_indices.len().div_ceil(4);
        let mesh_start = instance_start + self.scene.instance_indices.len().div_ceil(4);
        let card_start = mesh_start + 6 * self.scene.instances.len();
        let page_start = card_start + 7 * self.scene.card_count;
        let count = self.renderer.page_table_size();
        Ok(rhi::FRHICardCapture {
            feedback: self.renderer.feedback().clone(),
            feedback_jitter: self
                .renderer
                .feedback
                .tile_jitter(self.surface_cache.feedback.tile_size()),
            feedback_parameters: rhi::FRHISurfaceCacheFeedbackParameters {
                enabled: self.surface_cache.feedback.enabled && !self.surface_cache.freeze,
                tile_size: self.surface_cache.feedback.tile_size(),
                unique_elements: self.surface_cache.feedback.unique_elements(),
                res_level_bias: self.surface_cache.feedback.res_level_bias(),
            },
            feedback_frame: self.renderer.lighting_frame_index(),
            previous_cards: self.previous_cards.clone(),
            previous_page_table: self.previous_page_table.clone(),
            radiosity: self.radiosity,
            compression: rhi::ESurfaceCacheCompression::from_setting(self.surface_cache.compress),
            diffuse_color_boost: diffuse_color_boost.max(1.).recip(),
            direct_lights: [0; 2],
            direct_light_slots: Vec::new(),
            lighting: self
                .lighting
                .ranges(page_start + 4 * count + count.div_ceil(2)),
            card_data: [card_start, 7 * self.scene.card_count],
            mesh_data: [mesh_start, 6 * self.scene.instances.len()],
            page_table: [page_start + 4 * count, 2 * count],
            primitive_map: [base, self.scene.primitive_indices.len()],
            instance_map: [instance_start, self.scene.instance_indices.len()],
            reset: self.renderer.initial_capture,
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
        let pages = self.renderer.page_table_size();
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
        let mut null_page = [[0.; 4]; 4];
        null_page[0][0] = f32::from_bits(u32::MAX);
        let slots = self.renderer.page_owners.slots();
        for (id, owner) in slots.iter().enumerate() {
            match owner {
                Some((card, 0)) => {
                    if let Some(mip) = self.renderer.mip_for_page(*card, id) {
                        for row in mip.card_page_data(*card as u32, self.renderer.atlas_size) {
                            data.append_vectors(&row);
                        }
                    }
                }
                Some(_) => {}
                None => data.append_vectors(&null_page),
            }
        }
        data.append_rows(&self.packed_page_table);
    }

    /// Preserve exactly the bytes used by the last frame before reusing the packing allocations.
    fn encode_page_addresses(&mut self) -> Result<(), String> {
        if self
            .renderer
            .pages
            .iter()
            .any(|page| page.resample_last_lighting || page.copy_card_index.is_some())
        {
            self.previous_cards = self.packed_cards.bytes().into();
            self.previous_page_table = self.packed_page_table.bytes().into();
        } else {
            self.previous_cards = Default::default();
            self.previous_page_table = Default::default();
        }
        let mut cards = std::mem::take(&mut self.packed_cards);
        let mut table = std::mem::take(&mut self.packed_page_table);
        cards.reset();
        table.reset();
        self.upload_cards(&mut cards)
            .map_err(|e| format!("Pack current card transforms: {e}"))?;
        self.upload_page_table(&mut table);
        let card_rows = 7 * self.scene.card_count;
        let table_rows = self.renderer.page_table_size().div_ceil(2);
        if cards.bytes().len() != card_rows * 16 || table.bytes().len() != table_rows * 16 {
            return Err(format!(
                "Invalid Lumen address layout, expected {card_rows} card rows and {table_rows} table rows"
            ));
        }
        self.packed_cards = cards;
        self.packed_page_table = table;
        Ok(())
    }

    /// Encode card transforms and their mip descriptors in scene order.
    fn upload_cards(&self, data: &mut FShaderParameters) -> Result<(), String> {
        let scene = &self.scene;
        let mut mips = self.renderer.locked_mips.iter().enumerate();
        for mesh in &scene.instances {
            for card in &mesh.cards {
                let (index, mip) = mips
                    .next()
                    .ok_or("Missing locked card state during upload")?;
                card.upload(
                    data,
                    u32::from(mesh.lighting_channel_mask),
                    mip.as_ref(),
                    self.renderer.high_res_mip(index),
                );
            }
        }
        Ok(())
    }

    /// Pack pairs of page entries into the raw two-word lookup table.
    fn upload_page_table(&self, data: &mut FShaderParameters) {
        let slots = self.renderer.page_owners.slots();
        for (pair_index, pair) in slots.chunks(2).enumerate() {
            let mut words = [0.; 4];
            for (lane, (out, owner)) in words
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .zip(pair)
                .enumerate()
            {
                if let Some((card, local)) = owner
                    && let Some(mip) = self.renderer.mip_for_page(*card, 2 * pair_index + lane)
                    && let Some(sample) = mip.entries()[*local].sample
                {
                    out.copy_from_slice(&sample.gpu_data().map(f32::from_bits));
                }
            }
            data.append_vectors(&[words]);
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
        data.append_rows(&self.packed_cards);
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
