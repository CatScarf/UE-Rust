use crate::lumen_mesh_cards::{
    FLumenCard, FLumenMipMapDesc, MIN_RES_LEVEL, PHYSICAL_PAGE_SIZE, VIRTUAL_PAGE_SIZE,
};
use std::collections::BTreeMap;

type Point = [u32; 2];

/// Keep instance bounds in world space even when a render batch merges several transforms.
#[derive(Clone, Copy, Debug)]
pub struct FLumenPrimitiveGroupCullingInfo {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub emissive_light_source: bool,
}

impl FLumenPrimitiveGroupCullingInfo {
    /// Test the scaled face area before requesting a card representation.
    pub fn from_instance(
        bounds: ue_core::box_sphere_bounds::FBoxSphereBounds,
        bounds_scale: f32,
        transform: ue_core::transform::FTransform,
        emissive_light_source: bool,
    ) -> Option<Self> {
        Self::track_primitive_instance(bounds, transform, emissive_light_source)
            .then(|| Self::instance_bounds(bounds, bounds_scale, transform, emissive_light_source))
    }

    /// Admit the entire primitive if any component instance passes this area threshold.
    pub fn track_primitive_instance(
        bounds: ue_core::box_sphere_bounds::FBoxSphereBounds,
        transform: ue_core::transform::FTransform,
        emissive_light_source: bool,
    ) -> bool {
        let [x, y, z]: [f64; 3] =
            std::array::from_fn(|i| 2. * bounds.box_extent[i] * transform.scale[i].abs());
        let area = (y * z).max(x * z).max(x * y) as f32;
        area > crate::lumen_mesh_cards::min_surface_area(emissive_light_source)
    }

    /// Derive world bounds for one member of an already admitted component.
    pub fn instance_bounds(
        bounds: ue_core::box_sphere_bounds::FBoxSphereBounds,
        bounds_scale: f32,
        transform: ue_core::transform::FTransform,
        emissive_light_source: bool,
    ) -> Self {
        let [min, max] = bounds
            .transform_by(transform)
            .scaled(bounds_scale)
            .render_bounds();
        Self {
            min,
            max,
            emissive_light_source,
        }
    }

    /// Union the per-instance world boxes for the first culling stage.
    pub fn include_instance(&mut self, other: &Self) {
        for axis in 0..3 {
            self.min[axis] = self.min[axis].min(other.min[axis]);
            self.max[axis] = self.max[axis].max(other.max[axis]);
        }
        self.emissive_light_source |= other.emissive_light_source;
    }

    /// Return the distance to the nearest point on the box over all camera origins.
    pub fn distance_squared(&self, origins: &[[f64; 3]]) -> f32 {
        let mut nearest = f32::MAX;
        for point in origins {
            let mut d = 0.;
            for (axis, &position) in point.iter().enumerate() {
                let gap = (f64::from(self.min[axis]) - position)
                    .max(position - f64::from(self.max[axis]))
                    .max(0.);
                d += gap * gap;
            }
            nearest = nearest.min(d as f32);
        }
        nearest
    }

    /// Use the longest world half axis for the primitive-level density bound.
    pub fn max_extent(&self) -> f32 {
        self.max
            .into_iter()
            .zip(self.min)
            .map(|(hi, lo)| 0.5 * (hi - lo))
            .fold(0., f32::max)
    }
}

#[derive(Debug)]
struct FPageBinAllocation {
    coord: Point,
    width: u32,
    free: u32,
    occupied: Vec<u64>,
}

impl FPageBinAllocation {
    /// Reserve a rectangular lattice and mask out unused bits of the final word.
    fn new(coord: Point, size: Point) -> Self {
        let count = size[0] * size[1];
        let mut occupied = vec![0; count.div_ceil(64) as usize];
        if !count.is_multiple_of(64)
            && let Some(last) = occupied.last_mut()
        {
            *last = u64::MAX << (count % 64);
        }
        Self {
            coord,
            width: size[0],
            free: count,
            occupied,
        }
    }

    /// Set the first zero bit in row-major order.
    fn add(&mut self) -> Option<Point> {
        if self.free == 0 {
            return None;
        }
        let (i, word) = self
            .occupied
            .iter_mut()
            .enumerate()
            .find(|(_, word)| **word != u64::MAX)?;
        let bit = word.trailing_ones();
        *word |= 1 << bit;
        self.free -= 1;
        let index = i as u32 * 64 + bit;
        Some([index % self.width, index / self.width])
    }

    /// Release a live element without changing the order of its peers.
    fn remove(&mut self, [x, y]: Point) -> Result<(), String> {
        let index = y * self.width + x;
        let word = self
            .occupied
            .get_mut((index / 64) as usize)
            .ok_or("Page coordinate exceeds allocation")?;
        let mask = 1u64 << (index % 64);
        if *word & mask == 0 {
            return Err(format!("Page element {x},{y} is already free"));
        }
        *word &= !mask;
        self.free += 1;
        Ok(())
    }
}

#[derive(Debug)]
struct FPageBin {
    size_in_elements: Point,
    pages: Vec<FPageBinAllocation>,
}

impl FPageBin {
    /// Create an independent list for every physical suballocation shape.
    fn new(resolution: Point) -> Self {
        Self {
            size_in_elements: resolution.map(|n| PHYSICAL_PAGE_SIZE / n),
            pages: Vec::new(),
        }
    }

    /// Prefer the earliest partial physical page of the requested shape.
    fn allocate(&mut self, atlas: &mut FPageBinAllocation) -> Option<(Point, Point)> {
        let page = if let Some(index) = self.pages.iter().position(|page| page.free != 0) {
            &mut self.pages[index]
        } else {
            let coord = atlas.add()?;
            self.pages
                .push(FPageBinAllocation::new(coord, self.size_in_elements));
            self.pages.last_mut()?
        };
        Some((page.coord, page.add()?))
    }

    /// Swap-remove a fully released page and return it to the global free list.
    fn release(&mut self, coord: Point, element: Point) -> Result<bool, String> {
        let index = self
            .pages
            .iter()
            .position(|p| p.coord == coord)
            .ok_or_else(|| format!("No bin page at {coord:?}"))?;
        let page = &mut self.pages[index];
        page.remove(element)
            .map_err(|e| format!("Free suballocation at {element:?}: {e}"))?;
        if page.free == self.size_in_elements[0] * self.size_in_elements[1] {
            self.pages.swap_remove(index);
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

#[derive(Debug)]
pub struct FAllocation {
    physical_page_coord: Point,
    min: Point,
    max: Point,
    sub_allocation: Option<Point>,
}

impl FAllocation {
    /// Return half-open pixel bounds inside the physical atlas.
    pub fn rect(&self) -> [Point; 2] {
        [self.min, self.max]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FPageTableSample {
    pub page_index: u32,
    pub atlas_bias: Point,
    pub res_level: Point,
}

#[derive(Debug)]
pub struct FLumenPageTableEntry {
    pub card_uv_rect: [f32; 4],
    pub sample: Option<FPageTableSample>,
    allocation: Option<FAllocation>,
}

impl FLumenPageTableEntry {
    /// Dilate interior edges only, retaining exact external card boundaries.
    fn new([x, y]: Point, [width, height]: Point) -> Self {
        let range = |n: u32, count: u32| {
            let mut a = n as f32 / count as f32;
            let mut b = (n + 1) as f32 / count as f32;
            let border = 0.5
                * (PHYSICAL_PAGE_SIZE - VIRTUAL_PAGE_SIZE) as f32
                * ((b - a) / PHYSICAL_PAGE_SIZE as f32);
            if n > 0 {
                a -= border;
            }
            if n + 1 < count {
                b += border;
            }
            [a, b]
        };
        let [u0, u1] = range(x, width);
        let [v0, v1] = range(y, height);
        Self {
            card_uv_rect: [u0, v0, u1, v1],
            sample: None,
            allocation: None,
        }
    }

    /// Expose only actual mappings, independently of fallback sampling.
    pub fn physical_rect(&self) -> Option<[Point; 2]> {
        self.allocation.as_ref().map(FAllocation::rect)
    }
}

#[derive(Debug)]
pub struct FLumenSurfaceCacheAllocator {
    atlas: FPageBinAllocation,
    bins: BTreeMap<Point, FPageBin>,
}

impl FLumenSurfaceCacheAllocator {
    /// Reserve physical pages with a separate first-free map per bin size.
    pub fn new(size: Point) -> Result<Self, String> {
        if size.contains(&0) || size.iter().any(|&n| n > 64) {
            return Err(format!("Invalid Lumen atlas page count {size:?}"));
        }
        Ok(Self {
            atlas: FPageBinAllocation::new([0; 2], size),
            bins: BTreeMap::new(),
        })
    }

    /// Reserve a transient target in the order of submitted capture pages.
    pub(super) fn capture_rect(&mut self, mip: &FLumenSurfaceMipMap) -> Option<[Point; 2]> {
        self.allocate(&mip.desc).map(|allocation| allocation.rect())
    }

    /// Count entirely unused pages without including partial bin allocations.
    pub fn free_pages(&self) -> u32 {
        self.atlas.free
    }

    /// Check whole-mip capacity before considering residual suballocation space.
    pub fn is_space_available(&self, mip: &FLumenSurfaceMipMap, single_page: bool) -> bool {
        let required = if single_page {
            1
        } else {
            mip.entries.len() as u32
        };
        self.atlas.free >= required
            || (mip.desc.sub_allocation
                && self
                    .bins
                    .get(&mip.desc.resolution)
                    .is_some_and(|bin| bin.pages.iter().any(|page| page.free != 0)))
    }

    /// Assign one physical rectangle with exact size matching for sub-page requests.
    fn allocate(&mut self, desc: &FLumenMipMapDesc) -> Option<FAllocation> {
        let size = desc.page_resolution;
        let (coord, element) = if desc.sub_allocation {
            let bin = self.bins.entry(size).or_insert_with(|| FPageBin::new(size));
            bin.allocate(&mut self.atlas)?
        } else {
            (self.atlas.add()?, [0; 2])
        };
        let min = std::array::from_fn(|i| coord[i] * PHYSICAL_PAGE_SIZE + element[i] * size[i]);
        let max = std::array::from_fn(|i| min[i] + size[i]);
        Some(FAllocation {
            physical_page_coord: coord,
            min,
            max,
            sub_allocation: desc.sub_allocation.then_some(size),
        })
    }

    /// Release the backing physical page once all its suballocations have gone.
    fn free(&mut self, allocation: &FAllocation) -> Result<(), String> {
        let coord = allocation.physical_page_coord;
        if let Some(size) = allocation.sub_allocation {
            let bin = self
                .bins
                .get_mut(&size)
                .ok_or_else(|| format!("Unknown Lumen bin {size:?}"))?;
            let element = std::array::from_fn(|i| {
                (allocation.min[i] - coord[i] * PHYSICAL_PAGE_SIZE) / size[i]
            });
            if !bin
                .release(coord, element)
                .map_err(|e| format!("Release Lumen bin {size:?}: {e}"))?
            {
                return Ok(());
            }
        }
        self.atlas
            .remove(coord)
            .map_err(|e| format!("Free physical page {coord:?}: {e}"))
    }
}

#[derive(Clone, Copy)]
pub(super) struct FLumenCardSharingInfo {
    pub card_index: usize,
    pub min_allocated_res_level: u32,
    pub axis_x_flipped: bool,
}

type CardId = crate::lumen_mesh_cards::FLumenCardId;

#[derive(Default)]
struct FCardSharingList {
    entries: Vec<Option<FLumenCardSharingInfo>>,
    free: Vec<usize>,
}

impl FCardSharingList {
    /// Reuse sparse slots in last-freed order without moving surviving cards.
    fn insert(&mut self, info: FLumenCardSharingInfo) -> usize {
        if let Some(slot) = self.free.pop() {
            self.entries[slot] = Some(info);
            slot
        } else {
            let slot = self.entries.len();
            self.entries.push(Some(info));
            slot
        }
    }

    /// Remove the previous allocation while preserving the lookup order of its peers.
    fn remove(&mut self, slot: usize, card: usize) -> Result<(), String> {
        let old = self
            .entries
            .get_mut(slot)
            .ok_or_else(|| format!("Missing sharing slot {slot} for card {card}"))?;
        if old.is_none_or(|info| info.card_index != card) {
            return Err(format!(
                "Sharing slot {slot} does not belong to card {card}"
            ));
        }
        *old = None;
        self.free.push(slot);
        Ok(())
    }

    /// Return the first source at or above the requested level in sparse array order.
    fn find(&self, level: u32) -> Option<FLumenCardSharingInfo> {
        self.entries
            .iter()
            .flatten()
            .find(|info| level <= info.min_allocated_res_level)
            .copied()
    }
}

#[derive(Default)]
pub(super) struct FLumenCardSharingInfoMap {
    lists: BTreeMap<CardId, FCardSharingList>,
    slots: BTreeMap<usize, (CardId, usize)>,
    pending_adds: Vec<(CardId, FLumenCardSharingInfo)>,
    pending_removes: Vec<(CardId, usize, usize)>,
}

impl FLumenCardSharingInfoMap {
    /// Keep all lookups tied to the immutable atlas at the start of this frame.
    pub fn find_matching_card_for_copy(
        &self,
        id: Option<CardId>,
        level: u32,
    ) -> Option<FLumenCardSharingInfo> {
        self.lists.get(&id?)?.find(level)
    }

    /// Stage a newly locked card for use by subsequent captures.
    pub fn add(&mut self, card: &FLumenCard, card_index: usize, level: u32) {
        if let Some(id) = card.sharing_id {
            self.pending_adds.push((
                id,
                FLumenCardSharingInfo {
                    card_index,
                    min_allocated_res_level: level,
                    axis_x_flipped: card.axis_x_flipped,
                },
            ));
        }
    }

    /// Defer retirement so an evicted source can still feed other pages this frame.
    pub fn remove(&mut self, card: usize) {
        if let Some((id, slot)) = self.slots.remove(&card) {
            self.pending_removes.push((id, slot, card));
        }
    }

    /// Reconcile removals before additions for each resource and projection.
    pub fn flush_pending_card_sharing_infos(&mut self) -> Result<(), String> {
        self.pending_removes.sort_by_key(|v| v.0);
        self.pending_adds.sort_by_key(|v| v.0);
        for (id, slot, card) in self.pending_removes.drain(..) {
            let list = self
                .lists
                .get_mut(&id)
                .ok_or_else(|| format!("No sharing group for card {card}"))?;
            list.remove(slot, card)
                .map_err(|e| format!("Retire shared projection {id:?}: {e}"))?;
            if list.entries.len() == list.free.len()
                && self
                    .pending_adds
                    .binary_search_by_key(&id, |v| v.0)
                    .is_err()
            {
                self.lists.remove(&id);
            }
        }
        for (id, info) in self.pending_adds.drain(..) {
            let slot = self.lists.entry(id).or_default().insert(info);
            if self.slots.insert(info.card_index, (id, slot)).is_some() {
                return Err(format!("Duplicate shared card {}", info.card_index));
            }
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct FLumenSurfaceMipMap {
    pub(super) allocation_level: u32,
    desc: FLumenMipMapDesc,
    first_page: u32,
    entries: Vec<FLumenPageTableEntry>,
}

impl FLumenSurfaceMipMap {
    /// Populate virtual page rectangles in local linear order before mapping.
    pub fn new(card: &FLumenCard, level: u32, first_page: u32) -> Result<Self, String> {
        let desc = card
            .mip_map_desc(level)
            .ok_or_else(|| format!("Invalid Lumen card level {level}"))?;
        let [width, height] = desc.size_in_pages;
        first_page
            .checked_add(width * height - 1)
            .ok_or("Surface page table overflow")?;
        let entries = (0..width * height)
            .map(|i| FLumenPageTableEntry::new([i % width, i / width], desc.size_in_pages))
            .collect();
        Ok(Self {
            allocation_level: level,
            desc,
            first_page,
            entries,
        })
    }

    /// Return packed mip dimensions, page table base and the mean world texel extent.
    pub(super) fn card_data(&self, extent: [f32; 3]) -> ([u32; 2], f32) {
        let [x, y] = self.desc.size_in_pages;
        let [width, height] = self.desc.resolution;
        let mean = 0.5 * (extent[0] / width as f32 + extent[1] / height as f32);
        ([x | (y << 16), self.first_page], mean)
    }

    /// Bind a new virtual span before attaching physical allocations.
    pub(super) fn assign_span(&mut self, span: std::ops::Range<usize>) -> Result<(), String> {
        if self.entries.len() != span.len()
            || self.entries.iter().any(|page| page.allocation.is_some())
        {
            return Err(format!("Cannot relocate mapped surface to {span:?}"));
        }
        self.first_page =
            u32::try_from(span.start).map_err(|e| format!("Page table offset: {e}"))?;
        Ok(())
    }

    /// Locate all addresses released together when a card changes resolution.
    pub(super) fn span(&self) -> std::ops::Range<usize> {
        let first = self.first_page as usize;
        first..first + self.entries.len()
    }

    /// Inspect table entries in GPU page order.
    pub fn entries(&self) -> &[FLumenPageTableEntry] {
        &self.entries
    }

    /// Set the page's own sampling address on its first physical allocation.
    pub fn map_page(
        &mut self,
        index: usize,
        atlas: &mut FLumenSurfaceCacheAllocator,
    ) -> Result<bool, String> {
        let entry = self
            .entries
            .get_mut(index)
            .ok_or_else(|| format!("Map missing card page {index}"))?;
        if entry.allocation.is_some() {
            return Ok(false);
        }
        let allocation = atlas
            .allocate(&self.desc)
            .ok_or_else(|| format!("Atlas full mapping card page {index}"))?;
        entry.sample = Some(FPageTableSample {
            page_index: self.first_page + index as u32,
            atlas_bias: allocation.min.map(|n| n >> MIN_RES_LEVEL),
            res_level: self.desc.res_level,
        });
        entry.allocation = Some(allocation);
        Ok(true)
    }

    /// Unmap a page without releasing its virtual range.
    pub fn unmap_page(
        &mut self,
        index: usize,
        atlas: &mut FLumenSurfaceCacheAllocator,
    ) -> Result<(), String> {
        let entry = self
            .entries
            .get_mut(index)
            .ok_or_else(|| format!("Unmap missing card page {index}"))?;
        if let Some(allocation) = &entry.allocation {
            atlas
                .free(allocation)
                .map_err(|e| format!("Unmap card page {index}: {e}"))?;
            entry.allocation = None;
        }
        entry.sample = None;
        Ok(())
    }

    /// Propagate the coarser sampling address only into unbacked child pages.
    pub fn update_fallback(&mut self, parent: &Self) -> Result<(), String> {
        let [w, h] = self.desc.size_in_pages;
        let [pw, ph] = parent.desc.size_in_pages;
        if pw > w || ph > h {
            return Err("Surface cache fallback must be a coarser mip".into());
        }
        for (i, entry) in self.entries.iter_mut().enumerate() {
            if entry.allocation.is_none() {
                let x = i as u32 % w * pw / w;
                let y = i as u32 / w * ph / h;
                entry.sample = parent.entries[(x + y * pw) as usize].sample;
            }
        }
        Ok(())
    }
}

impl FPageTableSample {
    /// Pack the atlas origin, sampling levels and fallback page for the shader.
    pub fn gpu_data(self) -> [u32; 2] {
        let [x, y] = self.atlas_bias;
        let [u, v] = self.res_level;
        [
            (x & 4095) | ((y & 4095) << 12) | ((u & 15) << 24) | ((v & 15) << 28),
            self.page_index,
        ]
    }
}

impl FLumenSurfaceMipMap {
    /// Emit a four-row capture descriptor for each mapped page of this level.
    pub fn card_page_data(
        &self,
        card_index: u32,
        atlas_size: Point,
    ) -> impl Iterator<Item = [[f32; 4]; 4]> + '_ {
        let inverse = atlas_size.map(|v| 1. / v as f32);
        let count = self.desc.size_in_pages;
        let tile_count =
            std::array::from_fn::<_, 2, _>(|i| count[i] * self.desc.page_resolution[i] / 8);
        self.entries.iter().map(move |entry| {
            let [min, max] = entry.physical_rect().unwrap_or([[0; 2]; 2]);
            let width = (max[0] - min[0]) as f32;
            let height = (max[1] - min[1]) as f32;
            let [x, y, z, w] = entry.card_uv_rect;
            let dx = if width > 0. { (z - x) / width } else { 0. };
            let dy = if height > 0. { (w - y) / height } else { 0. };
            [
                [
                    f32::from_bits(card_index),
                    f32::from_bits(self.first_page),
                    width,
                    height,
                ],
                entry.card_uv_rect,
                [
                    min[0] as f32 * inverse[0],
                    min[1] as f32 * inverse[1],
                    max[0] as f32 * inverse[0],
                    max[1] as f32 * inverse[1],
                ],
                [
                    dx,
                    dy,
                    f32::from_bits(tile_count[0]),
                    f32::from_bits(tile_count[1]),
                ],
            ]
        })
    }
}
