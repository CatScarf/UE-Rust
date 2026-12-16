use crate::lumen_mesh_cards::{FLumenCard, FLumenMeshCards, MIN_RES_LEVEL, PHYSICAL_PAGE_SIZE};
use crate::lumen_scene::{FLumenSurfaceCacheAllocator, FLumenSurfaceMipMap};
use std::array::from_fn;
use ue_engine::scalability::FSurfaceCacheSettings;

/// Track the primary directional and sky light independently of the view projection.
#[derive(Clone, Copy, Debug, Default)]
pub struct FLumenGlobalLightingState {
    pub directional_light_color: Option<[f32; 3]>,
    pub sky_light_color: Option<[f32; 3]>,
}

impl FLumenGlobalLightingState {
    /// Compare peak radiance with the floor used for disabled lights.
    fn peak(color: Option<[f32; 3]>) -> f32 {
        color
            .unwrap_or_default()
            .into_iter()
            .fold(0.00001, f32::max)
    }

    /// Propagate changes beyond a fourfold increase or decrease in either source.
    pub fn propagates_change(self, previous: Self) -> bool {
        [
            (
                previous.directional_light_color,
                self.directional_light_color,
            ),
            (previous.sky_light_color, self.sky_light_color),
        ]
        .into_iter()
        .any(|(old, new)| {
            let ratio = Self::peak(old) / Self::peak(new);
            !(0.25..=4.).contains(&ratio)
        })
    }
}

pub struct FLumenCardClipSphereCulling {
    radius: f32,
    guard: f32,
    base_density: f32,
}

impl FLumenCardClipSphereCulling {
    /// Establish the inner and outer bands from the clip sphere diameter.
    pub fn new(radius: f32, guard_fraction: f32, texel_density: f32) -> Option<Self> {
        Self::with_density_limit(
            radius,
            guard_fraction,
            texel_density,
            FSurfaceCacheSettings::default().max_texel_density(),
        )
    }

    /// Quantize the base density at half the configured level-zero radius.
    fn with_density_limit(
        radius: f32,
        guard_fraction: f32,
        texel_density: f32,
        maximum: f32,
    ) -> Option<Self> {
        (radius > 0.).then(|| Self {
            radius,
            guard: radius * (2. * guard_fraction).clamp(0., 1.),
            base_density: (texel_density / (0.5 * radius)).min(maximum),
        })
    }

    /// Quantize density to the enclosing clip level.
    fn desired(&self, distance: f32, extent: f32, radius: f32) -> f32 {
        let level = (distance * radius.recip()).max(1.).log2();
        let density = (-level.ceil()).exp2() * self.base_density;
        density * extent
    }

    /// Retain a visible card's level within the hysteresis band.
    pub fn resolution(&self, distance: f32, extent: f32, current: Option<u32>) -> f32 {
        if let Some(level) = current {
            let min = self.desired(distance, extent, self.radius - self.guard);
            let max = self.desired(distance, extent, self.radius + 2. * self.guard);
            (level as f32).exp2().clamp(min, max)
        } else {
            self.desired(distance, extent, self.radius)
        }
    }
}

#[derive(Clone, Copy)]
pub struct FSurfaceCacheRequest {
    pub card_index: usize,
    pub res_level: u32,
    pub distance_bin: usize,
    pub(super) local_page: Option<usize>,
}

impl FSurfaceCacheRequest {
    /// Bucket continuous request distances after the near-field priority plateau.
    pub(super) fn distance_bin(distance: f32) -> usize {
        ((distance - 1000.) as u32).max(1).ilog2().min(15) as usize
    }
}

#[derive(Clone, Copy)]
pub(super) struct FMeshCardsAdd {
    pub primitive_group_index: usize,
    pub draw: usize,
    pub instance: usize,
    distance_squared: f32,
}

#[derive(Default)]
pub(super) struct FLumenSurfaceCacheCullPrimitivesTask {
    pending: Vec<FMeshCardsAdd>,
}

impl FLumenSurfaceCacheCullPrimitivesTask {
    /// Queue a valid near-field primitive without changing the instance remap.
    pub fn add(&mut self, group: usize, draw: usize, instance: usize, distance_squared: f32) {
        self.pending.push(FMeshCardsAdd {
            primitive_group_index: group,
            draw,
            instance,
            distance_squared,
        });
    }

    /// Report admission attempts before resolving the selected mesh assets.
    pub fn has_requests(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Keep the nearest additions when more than one frame of primitives is waiting.
    pub fn select(&mut self, captures: usize) -> Vec<FMeshCardsAdd> {
        let mut pending = std::mem::take(&mut self.pending);
        let limit = 2 * captures;
        if pending.len() > limit {
            let compare = |a: &FMeshCardsAdd, b: &FMeshCardsAdd| {
                a.distance_squared
                    .total_cmp(&b.distance_squared)
                    .then(a.primitive_group_index.cmp(&b.primitive_group_index))
            };
            pending.select_nth_unstable_by(limit, compare);
            pending.truncate(limit);
            pending.sort_unstable_by(compare);
        }
        pending
    }
}

pub struct FLumenSurfaceCacheUpdateMeshCardsTask {
    pub settings: FSurfaceCacheSettings,
    pub max_distance: f32,
    pub min_resolution: u32,
    pub max_resolution: u32,
    pub texel_density_scale: f32,
    pub clip_spheres: Option<FLumenCardClipSphereCulling>,
}

impl FLumenSurfaceCacheUpdateMeshCardsTask {
    /// Derive continuous near-field settings from the view family.
    pub fn new(
        max_distance: f32,
        detail: f32,
        surface_cache_resolution: f32,
        fast_camera: bool,
    ) -> Self {
        Self::from_settings(
            max_distance,
            detail,
            surface_cache_resolution,
            false,
            FSurfaceCacheSettings::for_camera(fast_camera),
        )
    }

    /// Derive primitive admission and locked mip settings from the same quality layer.
    pub fn from_settings(
        max_distance: f32,
        detail: f32,
        surface_cache_resolution: f32,
        orthographic: bool,
        settings: FSurfaceCacheSettings,
    ) -> Self {
        let detail = detail.clamp(0.125, 8.);
        let minimum = if orthographic && settings.ortho_min_resolution > 0 {
            settings.ortho_min_resolution
        } else {
            settings.card_min_resolution
        };
        let min_resolution =
            ((minimum as f32 / detail * surface_cache_resolution).round() as u32).clamp(1, 1024);
        let limit = if settings.fast_camera {
            settings.card_max_resolution / 2
        } else {
            settings.card_max_resolution
        };
        let max_resolution = ((limit as f32 * surface_cache_resolution).round() as u32).max(1);
        let texel_density_scale = settings.texel_density_scale()
            * surface_cache_resolution
            * if settings.fast_camera { 0.2 } else { 1. };
        let clip_spheres = FLumenCardClipSphereCulling::with_density_limit(
            settings.clip_sphere_radius(),
            settings.guard_band_fraction(),
            texel_density_scale,
            settings.max_texel_density(),
        );
        Self {
            settings,
            max_distance: max_distance + settings.capture_margin(),
            min_resolution,
            max_resolution,
            texel_density_scale,
            clip_spheres,
        }
    }

    /// Fast camera mode doubles the page budget before primitive admission is bounded.
    pub fn captures_per_frame(&self) -> usize {
        self.settings.captures_per_frame as usize * if self.settings.fast_camera { 2 } else { 1 }
    }

    /// Bound page processing separately from request selection and primitive admission.
    pub fn tile_capture_limit(&self) -> usize {
        if self.settings.freeze {
            0
        } else if self.settings.recapture_every_frame {
            i32::MAX as usize
        } else {
            self.captures_per_frame()
        }
    }

    /// Test the component box without applying the per-instance projected-size threshold.
    pub fn instance_range_visible(
        &self,
        info: &crate::lumen_scene::FLumenPrimitiveGroupCullingInfo,
        origins: &[[f64; 3]],
    ) -> bool {
        info.distance_squared(origins) <= self.max_distance * self.max_distance
    }

    /// Cull the primitive before asking the mesh card builder to resolve its faces.
    pub fn primitive_distance_squared(
        &self,
        group: &crate::lumen_scene::FLumenPrimitiveGroupCullingInfo,
        origins: &[[f64; 3]],
        visible: bool,
    ) -> Option<f32> {
        let distance_squared = group.distance_squared(origins);
        if distance_squared > self.max_distance * self.max_distance {
            return None;
        }
        let guard = if visible {
            self.clip_spheres.as_ref().map_or(0., |clip| clip.guard)
        } else {
            0.
        };
        let size = (self.texel_density_scale * group.max_extent())
            / (distance_squared.sqrt() - guard).max(1.)
            + 0.01;
        let minimum = if group.emissive_light_source {
            1.
        } else {
            self.min_resolution as f32
        };
        (size >= minimum).then_some(distance_squared)
    }

    /// Measure distance to the scaled box instead of the mesh pivot.
    fn viewer_distance(card: &FLumenCard, origins: &[[f32; 3]]) -> f32 {
        let mut nearest = f32::MAX;
        for origin in origins {
            let mut distance_squared = 0.;
            for (i, &v) in origin.iter().enumerate() {
                let low = card.mesh_origin[i] - card.mesh_extent[i];
                let high = card.mesh_origin[i] + card.mesh_extent[i];
                let gap = (low - v).max(v - high).max(0.);
                distance_squared += gap * gap;
            }
            nearest = nearest.min(distance_squared.sqrt().max(100.));
        }
        nearest
    }

    /// Compute a locked mip request for continuous or clip-sphere density.
    pub fn request(
        &self,
        card: &FLumenCard,
        index: usize,
        local_origins: &[[f32; 3]],
        scale: f32,
        emissive: bool,
        current: Option<u32>,
    ) -> Option<FSurfaceCacheRequest> {
        self.desired_request(card, index, local_origins, scale, emissive, current)
            .filter(|request| Some(request.res_level) != current)
    }

    /// Retain the desired level even if a visible card needs no new mapping.
    fn desired_request(
        &self,
        card: &FLumenCard,
        index: usize,
        local_origins: &[[f32; 3]],
        scale: f32,
        emissive: bool,
        current: Option<u32>,
    ) -> Option<FSurfaceCacheRequest> {
        let distance = Self::viewer_distance(card, local_origins);
        if distance >= self.max_distance {
            return None;
        }
        let extent = card.world_extent[0].max(card.world_extent[1]);
        let projected = if let Some(clip) = &self.clip_spheres {
            clip.resolution(distance, extent * scale, current)
        } else {
            (self.texel_density_scale * extent * scale / distance)
                .min(self.settings.max_texel_density() * extent)
        };
        let resolution = (self.settings.card_resolution(projected) as u32).min(self.max_resolution);
        if resolution == 0 {
            return None;
        }
        let snapped = resolution.checked_next_power_of_two()?;
        if snapped < if emissive { 1 } else { self.min_resolution } {
            return None;
        }
        let res_level = snapped.max(1 << MIN_RES_LEVEL).ilog2();

        let priority = if let Some(old) = current {
            let delta = old.abs_diff(res_level) as f32;
            distance + (1. - ((delta + 1.) / 3.).clamp(0., 1.)) * 2500.
        } else {
            distance
        };
        let distance_bin = FSurfaceCacheRequest::distance_bin(priority);
        Some(FSurfaceCacheRequest {
            card_index: index,
            local_page: None,
            res_level,
            distance_bin,
        })
    }

    /// Bound a normal camera update by both card admission and tile capture limits.
    pub fn select(requests: &mut Vec<FSurfaceCacheRequest>, budget: usize) {
        Self::select_with_limits(requests, budget, budget);
    }

    /// Use the fast camera limit to locate the last bucket and the base limit to trim it.
    fn select_with_limits(requests: &mut Vec<FSurfaceCacheRequest>, threshold: usize, base: usize) {
        if requests.len() < threshold {
            return;
        }
        if base == 0 || threshold == 0 {
            requests.clear();
            return;
        }
        let mut histogram = [0usize; 16];
        for request in requests.iter() {
            histogram[request.distance_bin] += 1;
        }
        let mut nearer = 0;
        for (last, count) in histogram.into_iter().enumerate() {
            if nearer + count < threshold {
                nearer += count;
                continue;
            }
            // A negative final-bucket quota never reaches zero during the native traversal.
            let mut boundary = base.wrapping_sub(nearer);
            let mut accepted = 0;
            requests.retain(|request| {
                if accepted == base || request.distance_bin > last {
                    return false;
                }
                if request.distance_bin == last {
                    if boundary == 0 {
                        return false;
                    }
                    boundary -= 1;
                }
                accepted += 1;
                true
            });
            break;
        }
    }

    /// Gather first-frame requests for standard near-field primitive groups.
    pub fn gather(
        &self,
        meshes: &[FLumenMeshCards],
        origins: &[[f64; 3]],
        budget: usize,
    ) -> Vec<FSurfaceCacheRequest> {
        let mut requests = Vec::new();
        let mut index = 0;
        let mut local = Vec::with_capacity(origins.len());
        for mesh in meshes {
            local.clear();
            local.extend(origins.iter().map(|&point| mesh.local_position(point)));
            for card in &mesh.cards {
                if let Some(request) =
                    self.request(card, index, &local, 1., mesh.emissive_light_source, None)
                {
                    requests.push(request);
                }
                index += 1;
            }
        }
        Self::select(&mut requests, budget);
        requests
    }
}

use crate::lumen_scene_card_capture::FCardPageRenderData;

pub struct FLumenCardRenderer {
    pub(super) settings: ue_engine::scalability::FSurfaceCacheSettings,
    origins: Vec<[f64; 3]>,
    pub(super) feedback: crate::lumen_surface_cache_feedback::FLumenSurfaceCacheFeedback,
    high_mips:
        std::collections::BTreeMap<usize, std::collections::BTreeMap<u32, FLumenSurfaceMipMap>>,
    unlocked: ue_core::binary_heap::FBinaryHeap<u32>,
    request_budget: usize,
    captures_per_frame: usize,
    refresh_fraction: f32,
    pub(super) frame: u32,
    pub(super) initial_capture: bool,
    tile_capture_limit: usize,
    sharing: crate::lumen_scene::FLumenCardSharingInfoMap,
    pending: Vec<FSurfaceCacheRequest>,
    last_capture: ue_core::binary_heap::FBinaryHeap<u32>,
    pages_to_recapture: ue_core::binary_heap::FBinaryHeap<u32>,
    pub(super) page_owners: crate::lumen_sparse_span_array::TSparseSpanArray<(usize, usize)>,
    pub(super) dirty_pages: Vec<usize>,
    desired_on_alloc: Vec<Option<u32>>,
    pub pages: Vec<FCardPageRenderData>,
    pub capture_texels: u64,
    pub locked_mips: Vec<Option<FLumenSurfaceMipMap>>,
    pub atlas: FLumenSurfaceCacheAllocator,
    pub atlas_size: [u32; 2],
    pub capture_size: [u32; 2],
}

impl FLumenCardRenderer {
    /// Resolve a virtual address to either a locked mip or a sparse higher resolution span.
    pub(super) fn mip_for_page(&self, card: usize, page: usize) -> Option<&FLumenSurfaceMipMap> {
        let mip = self.locked_mips.get(card)?.as_ref()?;
        if mip.span().contains(&page) {
            return Some(mip);
        }
        self.high_mips
            .get(&card)?
            .values()
            .find(|mip| mip.span().contains(&page))
    }

    /// Return the finest allocated page table, including entries sampled through a coarser parent.
    pub fn high_res_mip(&self, card: usize) -> Option<&FLumenSurfaceMipMap> {
        self.high_mips
            .get(&card)?
            .last_key_value()
            .map(|(_, mip)| mip)
    }

    /// Lighting advances the capture clock once before stamping page updates and ray feedback.
    pub fn lighting_frame_index(&self) -> u32 {
        if self.settings.update_frame_frozen() {
            self.frame
        } else {
            self.frame.wrapping_add(1).max(1)
        }
    }

    /// Prefer mirror-visible pages within the lighting shader's feedback window.
    pub(super) fn prioritize_high_resolution(&self, page: usize) -> bool {
        !self.high_mips.is_empty()
            && self
                .feedback
                .recently_used(page, self.lighting_frame_index())
    }

    /// Receive feedback only from the capture state that produced these virtual addresses.
    pub fn feedback(&self) -> &rhi::FRHISurfaceCacheFeedback {
        &self.feedback.readback
    }

    /// Rebuild all child fallback links in ascending resolution order.
    fn refresh_fallbacks(&mut self, card: usize) -> Result<(), String> {
        let Some(levels) = self.high_mips.get_mut(&card) else {
            return Ok(());
        };
        let mut parent = self.locked_mips[card]
            .as_ref()
            .ok_or_else(|| format!("Unlocked surface without parent on card {card}"))?;
        for mip in levels.values_mut() {
            mip.update_fallback(parent)
                .map_err(|e| format!("Refresh fallback for card {card}: {e}"))?;
            parent = mip;
        }
        Ok(())
    }

    /// Release the physical heap entries before returning a virtual mip to the sparse allocator.
    fn release_high_mip(&mut self, card: usize, level: u32) -> Result<(), String> {
        let levels = self
            .high_mips
            .get_mut(&card)
            .ok_or_else(|| format!("No high resolution surface for card {card}"))?;
        let mut mip = levels
            .remove(&level)
            .ok_or_else(|| format!("Missing high resolution level {level} on card {card}"))?;
        if levels.is_empty() {
            self.high_mips.remove(&card);
        }
        for (local, id) in mip.span().enumerate() {
            if self.page_owners.get(id) != Some(&(card, local)) {
                return Err(format!("Invalid owner for high resolution page {id}"));
            }
            self.unlocked.remove(id);
            self.last_capture.remove(id);
            self.pages_to_recapture.remove(id);
            mip.unmap_page(local, &mut self.atlas)
                .map_err(|e| format!("Unmap card {card} level {level} page {id}: {e}"))?;
        }
        self.dirty_pages.extend(mip.span());
        self.page_owners
            .remove_span(mip.span())
            .map_err(|e| format!("Retire card {card} level {level}: {e}"))
    }

    /// Preserve finer levels across a change in the locked resolution.
    fn release_levels_through(&mut self, card: usize, level: u32) -> Result<(), String> {
        while let Some((&first, _)) = self.high_mips.get(&card).and_then(|m| m.first_key_value()) {
            if first > level {
                break;
            }
            self.release_high_mip(card, first)
                .map_err(|e| format!("Trim sparse card {card}: {e}"))?;
        }
        Ok(())
    }

    /// Evict one old physical page and restore its fallback without disturbing mapped siblings.
    fn evict_oldest_allocation(&mut self, age: u32) -> Result<bool, String> {
        let Some((id, last)) = self.unlocked.top() else {
            return Ok(false);
        };
        if last.wrapping_add(age) > self.feedback.frame_index() {
            return Ok(false);
        }
        let &(card, local) = self
            .page_owners
            .get(id)
            .ok_or_else(|| format!("Missing owner of unlocked page {id}"))?;
        let mip = self
            .high_mips
            .get_mut(&card)
            .and_then(|levels| levels.values_mut().find(|mip| mip.span().contains(&id)))
            .ok_or_else(|| format!("No sparse mip for unlocked page {id}"))?;
        mip.unmap_page(local, &mut self.atlas)
            .map_err(|e| format!("Evict physical page {id}: {e}"))?;
        self.unlocked.remove(id);
        self.pages_to_recapture.remove(id);
        self.last_capture.remove(id);
        self.dirty_pages.push(id);
        if mip
            .entries()
            .iter()
            .all(|entry| entry.physical_rect().is_none())
        {
            let level = mip.allocation_level;
            self.release_high_mip(card, level)
                .map_err(|e| format!("Retire empty feedback level: {e}"))?;
        }
        self.refresh_fallbacks(card)
            .map_err(|e| format!("Restore page {id} parent: {e}"))?;
        Ok(true)
    }

    /// Update mapped timestamps before admitting new requests into the shared distance histogram.
    fn update_surface_cache_feedback(
        &mut self,
        cards: &[&FLumenCard],
        requests: &mut Vec<FSurfaceCacheRequest>,
    ) -> Result<(), String> {
        self.feedback
            .gather()
            .map_err(|e| format!("Gather card usage: {e}"))?;
        if !self.settings.feedback.enabled {
            return Ok(());
        }
        for request in
            self.feedback
                .requests(cards, &self.origins, self.settings.feedback.min_page_hits())
        {
            let card = request.card_index;
            let Some(locked) = self.locked_mips[card].as_ref() else {
                requests.push(request);
                continue;
            };
            if locked.allocation_level == request.res_level {
                continue;
            }
            let local = request.local_page.ok_or("Feedback without local page")?;
            let mapped = self
                .high_mips
                .get(&card)
                .and_then(|levels| levels.get(&request.res_level))
                .filter(|mip| mip.entries()[local].physical_rect().is_some());
            if let Some(mip) = mapped {
                let id = mip.span().start + local;
                self.unlocked
                    .update(self.feedback.frame_index(), id)
                    .map_err(|e| format!("Touch high resolution page {id}: {e}"))?;
            } else {
                requests.push(request);
            }
        }
        Ok(())
    }

    /// Reserve one contiguous page table span the first time a sparse level is requested.
    fn allocate_high_mip(
        &mut self,
        card: usize,
        mut mip: FLumenSurfaceMipMap,
    ) -> Result<(), String> {
        let levels = self.high_mips.entry(card).or_default();
        if levels.contains_key(&mip.allocation_level) {
            return Ok(());
        }
        let span = self
            .page_owners
            .add_span(mip.entries().len(), |local| (card, local))
            .map_err(|e| format!("Allocate feedback span for card {card}: {e}"))?;
        self.dirty_pages.extend(span.clone());
        mip.assign_span(span)
            .map_err(|e| format!("Set feedback page base for card {card}: {e}"))?;
        levels.insert(mip.allocation_level, mip);
        Ok(())
    }

    /// Admit only the requested page after every locked request has had a chance to allocate.
    fn map_high_res_page(
        &mut self,
        card: &FLumenCard,
        request: FSurfaceCacheRequest,
        temporary: &mut FLumenSurfaceCacheAllocator,
    ) -> Result<(), String> {
        let index = request.card_index;
        let level = request.res_level;
        let local = request
            .local_page
            .ok_or("Missing feedback page coordinate")?;
        if self.locked_mips[index]
            .as_ref()
            .is_none_or(|locked| locked.allocation_level >= level)
        {
            return Ok(());
        }
        let desc = FLumenSurfaceMipMap::new(card, level, 0)
            .map_err(|e| format!("Describe high resolution card {index}: {e}"))?;
        while !self.atlas.is_space_available(&desc, true) {
            let age = self.settings.feedback.tile_size().pow(2);
            if !self
                .evict_oldest_allocation(age)
                .map_err(|e| format!("Reserve sparse surface space: {e}"))?
            {
                return Ok(());
            }
        }
        if !temporary.is_space_available(&desc, true) || !card.capture_ready {
            return Ok(());
        }
        self.allocate_high_mip(index, desc)
            .map_err(|e| format!("Create feedback mip for card {index}: {e}"))?;
        let mip = self
            .high_mips
            .get_mut(&index)
            .and_then(|levels| levels.get_mut(&level))
            .ok_or_else(|| format!("Missing level {level} for card {index}"))?;
        if !mip
            .map_page(local, &mut self.atlas)
            .map_err(|e| format!("Allocate high resolution page {local}: {e}"))?
        {
            return Ok(());
        }
        let id = mip.span().start + local;
        let entry = &mip.entries()[local];
        let rect = entry
            .physical_rect()
            .ok_or("Missing high resolution destination")?;
        let capture = temporary
            .capture_rect(mip)
            .ok_or("Missing feedback capture allocation")?;
        self.unlocked
            .add(self.feedback.frame_index(), id)
            .map_err(|e| format!("Track unlocked page {id}: {e}"))?;
        self.last_capture
            .add(self.frame, id)
            .map_err(|e| format!("Track initial feedback capture {id}: {e}"))?;
        self.dirty_pages.push(id);
        self.capture_texels +=
            u64::from(capture[1][0] - capture[0][0]) * u64::from(capture[1][1] - capture[0][1]);
        self.pages.push(FCardPageRenderData::new(
            card,
            index,
            id as u32,
            entry.card_uv_rect,
            capture,
            rect,
            true,
        ));
        self.refresh_fallbacks(index)
            .map_err(|e| format!("Link high resolution card {index}: {e}"))
    }

    /// Count physically resident pages independently of virtual holes.
    pub fn resident_pages(&self) -> usize {
        self.page_owners
            .slots()
            .iter()
            .enumerate()
            .filter(|(id, slot)| {
                slot.is_some_and(|(card, local)| {
                    self.mip_for_page(card, *id)
                        .is_some_and(|mip| mip.entries()[local].physical_rect().is_some())
                })
            })
            .count()
    }

    /// Retain interior holes in all shader-visible buffer lengths.
    pub fn page_table_size(&self) -> usize {
        self.page_owners.num()
    }

    /// Retire the physical allocations, heap indices and contiguous virtual addresses together.
    fn free_virtual_surface(&mut self, index: usize) -> Result<(), String> {
        self.release_levels_through(index, u32::MAX)
            .map_err(|e| format!("Free sparse card {index}: {e}"))?;
        self.free_locked_surface(index)
            .map_err(|e| format!("Release card {index}: {e}"))
    }

    /// Detach the guaranteed parent without disturbing finer allocations.
    fn free_locked_surface(&mut self, index: usize) -> Result<(), String> {
        let Some(mip) = self.locked_mips[index].as_mut() else {
            return Ok(());
        };
        let span = mip.span();
        for (local, id) in span.clone().enumerate() {
            if self.page_owners.get(id) != Some(&(index, local)) {
                return Err(format!("Card {index} lost ownership of page {id}"));
            }
            self.last_capture
                .remove(id)
                .ok_or_else(|| format!("Page {id} has no capture timestamp"))?;
            self.pages_to_recapture.remove(id);
            mip.unmap_page(local, &mut self.atlas)
                .map_err(|e| format!("Unmap surface {index}, page {id}: {e}"))?;
        }
        self.dirty_pages.extend(span.clone());
        self.page_owners
            .remove_span(span)
            .map_err(|e| format!("Retire virtual card {index}: {e}"))?;
        self.desired_on_alloc[index] = None;
        self.sharing.remove(index);
        self.locked_mips[index] = None;
        Ok(())
    }

    /// Reevaluate page visibility in mesh space and defer replacement until space is available.
    fn update_surface_cache_mesh_cards(
        &mut self,
        meshes: &[FLumenMeshCards],
        origins: &[[f64; 3]],
        task: &FLumenSurfaceCacheUpdateMeshCardsTask,
    ) -> Result<(), String> {
        let count: usize = meshes.iter().map(|mesh| mesh.cards.len()).sum();
        if count < self.locked_mips.len() {
            return Err("Card topology contracted during view update".into());
        }
        self.locked_mips.resize_with(count, || None);
        self.desired_on_alloc.resize(count, None);
        self.pending.clear();
        let mut local = Vec::with_capacity(origins.len());
        let mut index = 0;
        for mesh in meshes {
            local.clear();
            if mesh.active {
                local.extend(origins.iter().map(|&p| mesh.local_position(p)));
            }
            for card in &mesh.cards {
                let current = self.desired_on_alloc[index];
                match task.desired_request(
                    card,
                    index,
                    &local,
                    1.,
                    mesh.emissive_light_source,
                    current,
                ) {
                    Some(request) if current != Some(request.res_level) => {
                        self.pending.push(request)
                    }
                    None if current.is_some() => self
                        .free_virtual_surface(index)
                        .map_err(|e| format!("Hide surface card {index}: {e}"))?,
                    _ => {}
                }
                index += 1;
            }
        }
        Ok(())
    }

    /// Consolidate retired ranges once before processing primitive updates.
    fn begin_update(&mut self) {
        self.page_owners.consolidate();
        self.dirty_pages.clear();
        self.initial_capture = false;
        self.frame = self.lighting_frame_index();
        self.pages.clear();
        self.capture_texels = 0;
    }

    /// Keep unaffected pages and histories alive when the camera moves.
    pub fn advance_view(
        &mut self,
        meshes: &[FLumenMeshCards],
        origins: &[[f64; 3]],
        task: &FLumenSurfaceCacheUpdateMeshCardsTask,
    ) -> Result<(), String> {
        self.begin_update();
        self.settings = task.settings;
        self.request_budget = task.settings.captures_per_frame as usize;
        self.captures_per_frame = task.captures_per_frame();
        self.tile_capture_limit = task.tile_capture_limit();
        self.refresh_fraction = task.settings.capture_refresh_fraction();
        self.capture_size = Self::capture_size(
            self.atlas_size,
            task.settings.capture_factor as f32,
            task.max_resolution,
        )
        .map(|n| n * PHYSICAL_PAGE_SIZE);
        self.origins.clear();
        self.origins.extend_from_slice(origins);
        if self.tile_capture_limit == 0 {
            return Ok(());
        }
        self.update_surface_cache_mesh_cards(meshes, origins, task)
            .map_err(|e| format!("Update locked mip visibility: {e}"))?;
        self.capture_pending(meshes)
            .map_err(|e| format!("Capture moved view: {e}"))
    }

    /// Continue a fixed view using its existing request list.
    pub fn advance(&mut self, meshes: &[FLumenMeshCards]) -> Result<(), String> {
        self.begin_update();
        self.capture_pending(meshes)
            .map_err(|e| format!("Capture stationary view: {e}"))
    }

    /// Schedule pending locked pages before assigning spare capacity to recaptures.
    fn capture_pending(&mut self, meshes: &[FLumenMeshCards]) -> Result<(), String> {
        if self.tile_capture_limit == 0 {
            return Ok(());
        }
        let cards: Vec<_> = meshes.iter().flat_map(|mesh| &mesh.cards).collect();
        if cards.len() != self.locked_mips.len() {
            return Err("Surface cache topology changed during capture".into());
        }

        let size = self.capture_size.map(|v| v / PHYSICAL_PAGE_SIZE);
        let mut temporary = FLumenSurfaceCacheAllocator::new(size)
            .map_err(|e| format!("Reset temporary capture pages: {e}"))?;
        self.allocate_pending(meshes, &cards, &mut temporary)
            .map_err(|e| format!("Continue surface capture: {e}"))?;
        self.process_invalidations(&cards, &mut temporary)
            .map_err(|e| format!("Recapture invalidated surface pages: {e}"))?;
        self.refresh(&cards, &mut temporary)
            .map_err(|e| format!("Refresh visible surface pages: {e}"))?;
        while self
            .evict_oldest_allocation(self.settings.keep_unused_pages)
            .map_err(|e| format!("Expire unused surface pages: {e}"))?
        {}
        self.feedback.invalidate_usage(&self.dirty_pages);
        Ok(())
    }

    /// Rebuild the distance histogram from outstanding requests only.
    fn allocate_pending(
        &mut self,
        meshes: &[FLumenMeshCards],
        cards: &[&FLumenCard],
        temporary: &mut FLumenSurfaceCacheAllocator,
    ) -> Result<(), String> {
        if self.captures_per_frame == 0 {
            return Ok(());
        }
        let mut requests = self.pending.clone();
        let locked_count = requests.len();
        self.update_surface_cache_feedback(cards, &mut requests)
            .map_err(|e| format!("Gather feedback requests: {e}"))?;
        // Native feedback is appended to task zero before the request histogram is traversed.
        if requests.len() > locked_count {
            let first_task_end: usize = meshes.iter().take(128).map(|mesh| mesh.cards.len()).sum();
            let insertion = self
                .pending
                .partition_point(|request| request.card_index < first_task_end);
            requests[insertion..].rotate_left(locked_count - insertion);
        }
        FLumenSurfaceCacheUpdateMeshCardsTask::select_with_limits(
            &mut requests,
            self.captures_per_frame,
            self.request_budget,
        );
        let mut sparse = Vec::new();
        for request in requests {
            if request.local_page.is_some() {
                if self.locked_mips[request.card_index]
                    .as_ref()
                    .is_some_and(|m| request.res_level > m.allocation_level)
                {
                    sparse.push(request);
                }
            } else {
                self.lock(cards[request.card_index], request, temporary)
                    .map_err(|e| format!("Allocate surface mip: {e}"))?;
            }
            if self.pages.len() + sparse.len() >= self.tile_capture_limit {
                break;
            }
        }
        for request in sparse {
            self.map_high_res_page(cards[request.card_index], request, temporary)
                .map_err(|e| format!("Capture sparse card page: {e}"))?;
        }
        self.sharing
            .flush_pending_card_sharing_infos()
            .map_err(|e| format!("Commit card sharing changes: {e}"))?;
        self.pending
            .retain(|request| self.desired_on_alloc[request.card_index] != Some(request.res_level));
        Ok(())
    }

    /// Retire the old shading bin after the current frame has finished reading it.
    pub(super) fn retire_shared_material(&mut self, card: usize) {
        self.sharing.remove(card);
    }

    /// Queue mapped pages in ascending card and local page order.
    pub fn invalidate_surface_cache(
        &mut self,
        range: std::ops::Range<usize>,
    ) -> Result<(), String> {
        if range.start > range.end || range.end > self.locked_mips.len() {
            return Err(format!("Invalid surface cache card span {range:?}"));
        }
        for card_index in range {
            let Some(mip) = self.locked_mips[card_index].as_ref() else {
                continue;
            };
            let sparse = self
                .high_mips
                .get(&card_index)
                .into_iter()
                .flat_map(|levels| levels.values());
            for mip in std::iter::once(mip).chain(sparse) {
                for (page_index, entry) in mip.span().zip(mip.entries()) {
                    if entry.physical_rect().is_none() {
                        continue;
                    }
                    if self.pages_to_recapture.key(page_index).is_some() {
                        self.pages_to_recapture
                            .update(self.frame, page_index)
                            .map_err(|e| {
                                format!("Reprioritize invalidated page {page_index}: {e}")
                            })?;
                    } else {
                        self.pages_to_recapture
                            .add(self.frame, page_index)
                            .map_err(|e| format!("Invalidate page {page_index}: {e}"))?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Retain the oldest outstanding request when the transient atlas fills.
    fn process_invalidations(
        &mut self,
        cards: &[&FLumenCard],
        temporary: &mut FLumenSurfaceCacheAllocator,
    ) -> Result<(), String> {
        if !self.settings.capture_invalidation {
            self.pages_to_recapture = Default::default();
            return Ok(());
        }
        while let Some((index, _)) = self.pages_to_recapture.top() {
            let captured = self
                .recapture_card_page(index, cards, temporary, u32::MAX)
                .map_err(|e| format!("Recapture invalidated page {index}: {e}"))?;
            if captured.is_none() {
                break;
            }
            self.pages_to_recapture.pop();
        }
        Ok(())
    }

    /// Schedule a resident page against the same temporary allocator used for new captures.
    fn recapture_card_page(
        &mut self,
        index: usize,
        cards: &[&FLumenCard],
        temporary: &mut FLumenSurfaceCacheAllocator,
        remaining_texels: u32,
    ) -> Result<Option<u32>, String> {
        let &(card_index, local) = self
            .page_owners
            .get(index)
            .ok_or_else(|| format!("No owner for refresh page {index}"))?;
        let mip = self
            .mip_for_page(card_index, index)
            .ok_or_else(|| format!("Missing mip for page {index}"))?;
        let entry = &mip.entries()[local];
        let rect = entry
            .physical_rect()
            .ok_or_else(|| format!("No atlas mapping for page {index}"))?;
        let cost = (rect[1][0] - rect[0][0]) * (rect[1][1] - rect[0][1]);
        if cost > remaining_texels || !temporary.is_space_available(mip, true) {
            return Ok(None);
        }
        let capture = temporary
            .capture_rect(mip)
            .ok_or("Failed to reserve card refresh rectangle")?;
        let mut page = FCardPageRenderData::new(
            cards[card_index],
            card_index,
            index as u32,
            entry.card_uv_rect,
            capture,
            rect,
            true,
        );
        page.retain_in_place = true;
        self.last_capture
            .update(self.frame, index)
            .map_err(|e| format!("Touch surface page {index}: {e}"))?;
        self.capture_texels += u64::from(cost);
        self.pages.push(page);
        Ok(Some(cost))
    }

    /// Revisit the least recently captured pages within both refresh budgets.
    fn refresh(
        &mut self,
        cards: &[&FLumenCard],
        temporary: &mut FLumenSurfaceCacheAllocator,
    ) -> Result<(), String> {
        let fraction = self.refresh_fraction;
        if fraction <= 0. || self.tile_capture_limit == 0 {
            return Ok(());
        }
        let area = self.capture_size[0] * self.capture_size[1];
        let mut texels =
            ((area as f32 * fraction) as u32).max(PHYSICAL_PAGE_SIZE * PHYSICAL_PAGE_SIZE);
        let count = ((self.tile_capture_limit as f32 * fraction) as usize)
            .clamp(1, self.tile_capture_limit);
        let remaining = self.tile_capture_limit.saturating_sub(self.pages.len());
        for _ in 0..count.min(remaining) {
            let Some((index, frame)) = self.last_capture.top() else {
                break;
            };
            if self.frame.wrapping_sub(frame) as i32 <= 0 {
                break;
            }
            let Some(cost) = self
                .recapture_card_page(index, cards, temporary, texels)
                .map_err(|e| format!("Refresh resident page {index}: {e}"))?
            else {
                break;
            };
            texels -= cost;
        }
        Ok(())
    }

    /// Size the temporary atlas to admit at least one maximum resolution card.
    fn capture_size(size: [u32; 2], factor: f32, limit: u32) -> [u32; 2] {
        let mult = factor.clamp(1., 1024.).sqrt().recip();
        let pages = size.map(|n| n / PHYSICAL_PAGE_SIZE);
        let max_card = limit.div_ceil(PHYSICAL_PAGE_SIZE);
        let mut capture =
            size.map(|n| ((n as f32 * mult + 0.5) as u32).div_ceil(PHYSICAL_PAGE_SIZE));
        if capture[0] * capture[1] < max_card.saturating_mul(max_card) {
            capture = [max_card; 2];
        }
        if capture[0].saturating_mul(capture[1]) > pages[0] * pages[1] {
            pages
        } else {
            capture
        }
    }

    /// Map the first locked level against both persistent and temporary atlas capacity.
    pub fn first_capture(
        meshes: &[FLumenMeshCards],
        origins: &[[f64; 3]],
        max_distance: f32,
        detail: f32,
        resolution: f32,
    ) -> Result<Self, String> {
        let task =
            FLumenSurfaceCacheUpdateMeshCardsTask::new(max_distance, detail, resolution, false);
        Self::capture_with_task(meshes, origins, &task, resolution)
            .map_err(|e| format!("Schedule default surface capture: {e}"))
    }

    /// Allocate both atlases with the same density policy as this view's culling task.
    pub fn capture_with_task(
        meshes: &[FLumenMeshCards],
        origins: &[[f64; 3]],
        task: &FLumenSurfaceCacheUpdateMeshCardsTask,
        resolution: f32,
    ) -> Result<Self, String> {
        let pending = task.gather(meshes, origins, usize::MAX);
        let pages = ((task.settings.atlas_size.div_ceil(PHYSICAL_PAGE_SIZE) as f32 * resolution)
            as u32)
            .clamp(1, 64);
        let atlas_size = [pages * PHYSICAL_PAGE_SIZE; 2];
        let atlas = FLumenSurfaceCacheAllocator::new([pages; 2])
            .map_err(|e| format!("Create surface cache: {e}"))?;
        let size = Self::capture_size(
            atlas_size,
            task.settings.capture_factor as f32,
            task.max_resolution,
        );
        let mut temporary = FLumenSurfaceCacheAllocator::new(size)
            .map_err(|e| format!("Create capture cache: {e}"))?;
        let cards: Vec<_> = meshes.iter().flat_map(|mesh| &mesh.cards).collect();
        let mut renderer = Self {
            feedback: Default::default(),
            origins: origins.to_vec(),
            high_mips: Default::default(),
            unlocked: Default::default(),
            settings: task.settings,
            request_budget: task.settings.captures_per_frame as usize,
            captures_per_frame: task.captures_per_frame(),
            tile_capture_limit: task.tile_capture_limit(),
            initial_capture: true,
            refresh_fraction: task.settings.capture_refresh_fraction(),
            frame: 1,
            sharing: Default::default(),
            pending,
            last_capture: Default::default(),
            pages_to_recapture: Default::default(),
            page_owners: Default::default(),
            dirty_pages: Vec::new(),
            desired_on_alloc: vec![None; cards.len()],
            pages: Vec::new(),
            capture_texels: 0,
            locked_mips: (0..cards.len()).map(|_| None).collect(),
            atlas,
            atlas_size,
            capture_size: size.map(|n| n * PHYSICAL_PAGE_SIZE),
        };
        if renderer.tile_capture_limit > 0 {
            renderer
                .allocate_pending(meshes, &cards, &mut temporary)
                .map_err(|e| format!("Schedule initial card captures: {e}"))?;
        }
        Ok(renderer)
    }

    /// Downshift only for physical pressure and defer requests when capture space runs out.
    fn lock(
        &mut self,
        card: &FLumenCard,
        request: FSurfaceCacheRequest,
        temporary: &mut FLumenSurfaceCacheAllocator,
    ) -> Result<(), String> {
        let card_index = request.card_index;

        let mut level = request.res_level;
        let mut mip = loop {
            let candidate = FLumenSurfaceMipMap::new(card, level, 0)
                .map_err(|e| format!("Card {card_index} level {level}: {e}"))?;
            while level == request.res_level && !self.atlas.is_space_available(&candidate, false) {
                if !self
                    .evict_oldest_allocation(2)
                    .map_err(|e| format!("Make space for locked card {card_index}: {e}"))?
                {
                    break;
                }
            }
            if self.atlas.is_space_available(&candidate, false) {
                break candidate;
            }
            if level == MIN_RES_LEVEL {
                return Ok(());
            }
            level -= 1;
        };
        if !temporary.is_space_available(&mip, false) || !card.capture_ready {
            return Ok(());
        }
        let previous = self.locked_mips[card_index].as_ref();
        let resample_last_lighting = previous.is_some();
        let invalidated = previous.is_some_and(|old| {
            old.span()
                .any(|page| self.pages_to_recapture.key(page).is_some())
        });
        let copy = if invalidated {
            None
        } else if self.settings.allow_downsample_from_self
            && previous.is_some_and(|old| level <= old.allocation_level)
        {
            Some((card_index, false))
        } else {
            self.sharing
                .find_matching_card_for_copy(card.sharing_id, level)
                .map(|source| {
                    (
                        source.card_index,
                        source.axis_x_flipped != card.axis_x_flipped,
                    )
                })
        };
        self.release_levels_through(card_index, level)
            .map_err(|e| format!("Replace sparse levels on card {card_index}: {e}"))?;
        self.free_locked_surface(card_index)
            .map_err(|e| format!("Replace mip of card {card_index}: {e}"))?;
        let span = self
            .page_owners
            .add_span(mip.entries().len(), |i| (card_index, i))
            .map_err(|e| format!("Allocate page table for card {card_index}: {e}"))?;
        let first = span.start as u32;
        self.dirty_pages.extend(span.clone());
        mip.assign_span(span)
            .map_err(|e| format!("Attach card {card_index} to page table: {e}"))?;
        for i in 0..mip.entries().len() {
            mip.map_page(i, &mut self.atlas)
                .map_err(|e| format!("Map card {card_index}: {e}"))?;
            let entry = &mip.entries()[i];
            let physical_rect = entry
                .physical_rect()
                .ok_or("Mapped page missing its rectangle")?;
            let capture_rect = temporary
                .capture_rect(&mip)
                .ok_or("Capture atlas exhausted after reservation")?;
            let [width, height]: [u32; 2] =
                from_fn(|axis| capture_rect[1][axis] - capture_rect[0][axis]);
            self.capture_texels += u64::from(width) * u64::from(height);
            let page_index = first as usize + i;
            self.last_capture
                .add(self.frame, page_index)
                .map_err(|e| format!("Track page {page_index}: {e}"))?;

            let mut page = FCardPageRenderData::new(
                card,
                card_index,
                first + i as u32,
                entry.card_uv_rect,
                capture_rect,
                physical_rect,
                resample_last_lighting,
            );
            if let Some((source, flipped)) = copy {
                page.copy_card_index = Some(
                    u32::try_from(source)
                        .map_err(|e| format!("Encode source card {source}: {e}"))?,
                );
                page.axis_x_flipped = flipped;
            }
            self.pages.push(page);
        }
        self.sharing.add(card, card_index, level);
        self.desired_on_alloc[card_index] = Some(request.res_level);
        self.locked_mips[card_index] = Some(mip);
        self.refresh_fallbacks(card_index)
            .map_err(|e| format!("Reparent sparse card {card_index}: {e}"))?;
        Ok(())
    }
}
