use crate::lumen_mesh_cards::{FLumenCard, FLumenMeshCards, MIN_RES_LEVEL, PHYSICAL_PAGE_SIZE};
use crate::lumen_scene::{FLumenSurfaceCacheAllocator, FLumenSurfaceMipMap};
use std::array::from_fn;

pub struct FLumenCardClipSphereCulling {
    radius: f32,
    guard: f32,
    base_density: f32,
}

impl FLumenCardClipSphereCulling {
    /// Establish the inner and outer bands from the clip sphere diameter.
    pub fn new(radius: f32, guard_fraction: f32, texel_density: f32) -> Option<Self> {
        (radius > 0.).then(|| Self {
            radius,
            guard: radius * (2. * guard_fraction).clamp(0., 1.),
            base_density: (texel_density / (0.5 * radius)).min(0.2),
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
}

pub struct FLumenSurfaceCacheUpdateMeshCardsTask {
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
        let detail = detail.clamp(0.125, 8.);
        let min_resolution =
            ((4. / detail * surface_cache_resolution).round() as u32).clamp(1, 1024);
        let limit = if fast_camera { 256. } else { 512. };
        let max_resolution = ((limit * surface_cache_resolution).round() as u32).max(1);
        let texel_density_scale =
            100. * surface_cache_resolution * if fast_camera { 0.2 } else { 1. };
        Self {
            max_distance,
            min_resolution,
            max_resolution,
            texel_density_scale,
            clip_spheres: None,
        }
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
        let distance = Self::viewer_distance(card, local_origins);
        if distance >= self.max_distance {
            return None;
        }
        let extent = card.world_extent[0].max(card.world_extent[1]);
        let projected = if let Some(clip) = &self.clip_spheres {
            clip.resolution(distance, extent * scale, current)
        } else {
            (self.texel_density_scale * extent * scale / distance).min(0.2 * extent)
        };
        let resolution = (projected as u32).min(self.max_resolution);
        if resolution == 0 {
            return None;
        }
        let snapped = resolution.checked_next_power_of_two()?;
        if snapped < if emissive { 1 } else { self.min_resolution } {
            return None;
        }
        let res_level = snapped.max(1 << MIN_RES_LEVEL).ilog2();
        if current == Some(res_level) {
            return None;
        }
        let priority = if let Some(old) = current {
            let delta = old.abs_diff(res_level) as f32;
            distance + (1. - ((delta + 1.) / 3.).clamp(0., 1.)) * 2500.
        } else {
            distance
        };
        let distance_bin = ((priority - 1000.) as u32).max(1).ilog2().min(15) as usize;
        Some(FSurfaceCacheRequest {
            card_index: index,
            res_level,
            distance_bin,
        })
    }

    /// Limit the furthest included bucket while preserving the original mesh traversal.
    pub fn select(requests: &mut Vec<FSurfaceCacheRequest>, budget: usize) {
        let mut histogram = [0usize; 16];
        for request in requests.iter() {
            histogram[request.distance_bin] += 1;
        }
        let mut left = budget;
        for (bucket, count) in histogram.into_iter().enumerate() {
            if count >= left {
                requests.retain(|request| {
                    if request.distance_bin < bucket {
                        return true;
                    }
                    if request.distance_bin > bucket || left == 0 {
                        return false;
                    }
                    left -= 1;
                    true
                });
                break;
            }
            left -= count;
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
                if let Some(request) = self.request(card, index, &local, 1., false, None) {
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
    pub(super) frame: u32,
    pending: Vec<FSurfaceCacheRequest>,
    last_capture: ue_core::binary_heap::FBinaryHeap<u32>,
    page_owners: Vec<(usize, usize)>,
    pub(super) allocation_order: Vec<usize>,
    pub pages: Vec<FCardPageRenderData>,
    pub capture_texels: u64,
    pub locked_mips: Vec<Option<FLumenSurfaceMipMap>>,
    pub atlas: FLumenSurfaceCacheAllocator,
    pub atlas_size: [u32; 2],
    pub capture_size: [u32; 2],
}

impl FLumenCardRenderer {
    const CAPTURES: usize = 300;
    /// Count virtual pages independently of the transient list of scheduled captures.
    pub fn resident_pages(&self) -> usize {
        self.page_owners.len()
    }

    /// Schedule pending locked pages before assigning spare capacity to recaptures.
    pub fn advance(&mut self, meshes: &[FLumenMeshCards]) -> Result<(), String> {
        let cards: Vec<_> = meshes.iter().flat_map(|mesh| &mesh.cards).collect();
        if cards.len() != self.locked_mips.len() {
            return Err("Surface cache topology changed during capture".into());
        }
        self.frame = self.frame.wrapping_add(1).max(1);
        self.pages.clear();
        self.capture_texels = 0;
        let size = self.capture_size.map(|v| v / PHYSICAL_PAGE_SIZE);
        let mut temporary = FLumenSurfaceCacheAllocator::new(size)
            .map_err(|e| format!("Reset temporary capture pages: {e}"))?;
        self.allocate_pending(&cards, &mut temporary)
            .map_err(|e| format!("Continue surface capture: {e}"))?;
        self.refresh(&cards, &mut temporary)
            .map_err(|e| format!("Refresh surface capture: {e}"))
    }

    /// Rebuild the distance histogram from outstanding requests only.
    fn allocate_pending(
        &mut self,
        cards: &[&FLumenCard],
        temporary: &mut FLumenSurfaceCacheAllocator,
    ) -> Result<(), String> {
        let mut requests = self.pending.clone();
        FLumenSurfaceCacheUpdateMeshCardsTask::select(&mut requests, Self::CAPTURES);
        for request in requests {
            self.lock(cards[request.card_index], request, temporary)
                .map_err(|e| format!("Allocate surface mip: {e}"))?;
            if self.pages.len() >= Self::CAPTURES {
                break;
            }
        }
        self.pending
            .retain(|request| self.locked_mips[request.card_index].is_none());
        Ok(())
    }

    /// Revisit the least recently captured pages within both refresh budgets.
    fn refresh(
        &mut self,
        cards: &[&FLumenCard],
        temporary: &mut FLumenSurfaceCacheAllocator,
    ) -> Result<(), String> {
        let fraction = 0.125;
        let area = self.capture_size[0] * self.capture_size[1];
        let mut texels =
            ((area as f32 * fraction) as u32).max(PHYSICAL_PAGE_SIZE * PHYSICAL_PAGE_SIZE);
        let count = ((Self::CAPTURES as f32 * fraction) as usize).clamp(1, Self::CAPTURES);
        let remaining = Self::CAPTURES.saturating_sub(self.pages.len());
        for _ in 0..count.min(remaining) {
            let Some((index, frame)) = self.last_capture.top() else {
                break;
            };
            if self.frame.wrapping_sub(frame) == 0 {
                break;
            }
            let (card_index, local) = self.page_owners[index];
            let mip = self.locked_mips[card_index]
                .as_ref()
                .ok_or_else(|| format!("Missing mip for page {index}"))?;
            let entry = &mip.entries()[local];
            let rect = entry
                .physical_rect()
                .ok_or_else(|| format!("No atlas mapping for page {index}"))?;
            let cost = (rect[1][0] - rect[0][0]) * (rect[1][1] - rect[0][1]);
            if cost > texels || !temporary.is_space_available(mip, true) {
                break;
            }
            let capture = temporary
                .capture_rect(mip)
                .ok_or("Failed to reserve card refresh rectangle")?;
            texels -= cost;
            self.capture_texels += u64::from(cost);
            self.pages.push(FCardPageRenderData::new(
                cards[card_index],
                card_index,
                index as u32,
                entry.card_uv_rect,
                capture,
                rect,
            ));
            self.last_capture
                .update(self.frame, index)
                .map_err(|e| format!("Touch surface page {index}: {e}"))?;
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
        if capture[0] * capture[1] < max_card * max_card {
            capture = [max_card; 2];
        }
        if capture[0] * capture[1] > pages[0] * pages[1] {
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
        let pending = task.gather(meshes, origins, usize::MAX);
        let pages =
            ((4096u32.div_ceil(PHYSICAL_PAGE_SIZE) as f32 * resolution) as u32).clamp(1, 64);
        let atlas_size = [pages * PHYSICAL_PAGE_SIZE; 2];
        let atlas = FLumenSurfaceCacheAllocator::new([pages; 2])
            .map_err(|e| format!("Create surface cache: {e}"))?;
        let size = Self::capture_size(atlas_size, 64., task.max_resolution);
        let mut temporary = FLumenSurfaceCacheAllocator::new(size)
            .map_err(|e| format!("Create capture cache: {e}"))?;
        let cards: Vec<_> = meshes.iter().flat_map(|mesh| &mesh.cards).collect();
        let mut renderer = Self {
            frame: 1,
            pending,
            last_capture: Default::default(),
            page_owners: Vec::new(),
            allocation_order: Vec::new(),
            pages: Vec::new(),
            capture_texels: 0,
            locked_mips: (0..cards.len()).map(|_| None).collect(),
            atlas,
            atlas_size,
            capture_size: size.map(|n| n * PHYSICAL_PAGE_SIZE),
        };
        renderer
            .allocate_pending(&cards, &mut temporary)
            .map_err(|e| format!("Schedule initial card captures: {e}"))?;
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
        let first = self.resident_pages() as u32;
        let mut level = request.res_level;
        let mut mip = loop {
            let candidate = FLumenSurfaceMipMap::new(card, level, first)
                .map_err(|e| format!("Card {card_index} level {level}: {e}"))?;
            if self.atlas.is_space_available(&candidate, false) {
                break candidate;
            }
            if level == MIN_RES_LEVEL {
                return Ok(());
            }
            level -= 1;
        };
        if !temporary.is_space_available(&mip, false) {
            return Ok(());
        }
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
            let page_index = self.page_owners.len();
            self.last_capture
                .add(self.frame, page_index)
                .map_err(|e| format!("Track page {page_index}: {e}"))?;
            self.page_owners.push((card_index, i));
            self.pages.push(FCardPageRenderData::new(
                card,
                card_index,
                first + i as u32,
                entry.card_uv_rect,
                capture_rect,
                physical_rect,
            ));
        }
        self.allocation_order.push(card_index);
        self.locked_mips[card_index] = Some(mip);
        Ok(())
    }
}
