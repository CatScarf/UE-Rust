use ue_engine::scalability::FLumenSceneViewSettings;

/// Lumen uses the same clipmap limit as the global distance field shader parameters.
const MAX_CLIPMAPS: u32 = 6;

/// Resolve a Lumen clipmap half-extent in world units.
pub fn clipmap_extent(settings: FLumenSceneViewSettings, level: i32) -> f32 {
    settings.clipmap_extent() * 2f32.powi(level)
}

/// Extend the base clipmap set to cover the requested scene view distance.
pub fn num_global_distance_field_clipmaps(settings: FLumenSceneViewSettings, distance: f32) -> u32 {
    let mut count = settings.num_clipmaps.min(MAX_CLIPMAPS);
    if clipmap_extent(settings, count as i32 + 1) <= distance {
        count += 2;
    } else if clipmap_extent(settings, count as i32) <= distance {
        count += 1;
    }
    (count + u32::from(settings.fast_camera)).min(MAX_CLIPMAPS)
}

#[derive(Default)]
pub struct FGlobalDistanceFieldViewStateData {
    previous: Option<([f64; 3], f32)>,
    velocity_offset: [f64; 3],
    frozen_origin: Option<[f64; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FLumenSceneView {
    pub origin: [f64; 3],
    pub max_card_distance: f32,
}

impl FGlobalDistanceFieldViewStateData {
    /// Advance the velocity accumulator using world time and the largest clipmap.
    fn update_velocity(
        &mut self,
        settings: FLumenSceneViewSettings,
        origin: [f64; 3],
        time: f32,
        clipmaps: u32,
    ) {
        if let Some((previous, timestamp)) = self
            .previous
            .filter(|&(_, last)| settings.fast_camera && time >= last)
        {
            let retention = settings.velocity_decay().powf(time - timestamp);
            self.velocity_offset = std::array::from_fn(|i| {
                self.velocity_offset[i] * f64::from(retention) + (origin[i] - previous[i])
            });
            if clipmaps > 0 {
                self.clamp_offset(clipmap_extent(settings, clipmaps as i32 - 1));
            }
        } else {
            self.velocity_offset = [0.; 3];
        }
        self.previous = Some((origin, time));
    }

    /// Bound drift per axis so that the view stays inside the tracked volume.
    fn clamp_offset(&mut self, extent: f32) {
        let limit = extent * 0.75;
        self.velocity_offset = self
            .velocity_offset
            .map(|v| f64::from((v as f32).clamp(-limit, limit)));
    }

    /// Resolve the persistent card camera independently from the raster projection.
    pub fn update(
        &mut self,
        settings: FLumenSceneViewSettings,
        origin: [f64; 3],
        time: f32,
        distance: f32,
        hardware_culling: bool,
    ) -> FLumenSceneView {
        let count = num_global_distance_field_clipmaps(settings, distance);
        let extent = clipmap_extent(settings, count as i32 - 1);
        self.update_velocity(settings, origin, time, count);
        let camera = if settings.update_view_origin {
            self.frozen_origin = None;
            std::array::from_fn(|i| origin[i] + self.velocity_offset[i])
        } else {
            *self.frozen_origin.get_or_insert(origin)
        };
        FLumenSceneView {
            origin: camera,
            max_card_distance: if hardware_culling {
                settings.culling_radius()
            } else {
                extent
            },
        }
    }
}

/// Per-axis dimensions shared by the virtual page table, physical atlas and coarse mip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FGlobalDistanceFieldLayout {
    pub num_clipmaps: u32,
    pub resolution: u32,
    pub mip_factor: u32,
    pub mip_resolution: u32,
    pub table: [u32; 3],
    pub atlas_pages: [u32; 3],
    pub separate_static: bool,
}

impl FGlobalDistanceFieldLayout {
    pub const PAGE: u32 = 7;
    pub const STORED_PAGE: u32 = 8;
    pub const COVERAGE_PAGE: u32 = 4;
    pub const CULL_GRID_FACTOR: u32 = 4;
    pub const INFLUENCE: f32 = 4.;

    /// Round to whole culling cells before computing occupancy over both cache layers.
    pub fn new(settings: FLumenSceneViewSettings, distance: f32) -> Result<Self, String> {
        let options = settings.global_distance_field;
        let num_clipmaps = num_global_distance_field_clipmaps(settings, distance);
        let resolution = options
            .resolution
            .checked_next_multiple_of(Self::PAGE * Self::CULL_GRID_FACTOR)
            .filter(|&v| v > 0)
            .ok_or("Invalid clipmap resolution")?;
        let mip_factor = options.mip_factor.clamp(1, 8);
        let mip_resolution = resolution.div_ceil(mip_factor);
        let pages = resolution / Self::PAGE;
        if pages > 256 || num_clipmaps == 0 {
            return Err(format!(
                "Invalid clipmap grid {pages} for {num_clipmaps} clipmaps"
            ));
        }
        let separate_static = options.separate_static;
        let layers = 1 + u32::from(separate_static);
        let count = pages
            .checked_pow(3)
            .and_then(|n| n.checked_mul(num_clipmaps * layers))
            .ok_or("Global distance field page table overflow")?;
        let occupied = (count as f32 * options.occupancy_ratio()).ceil() as u32;
        let depth = occupied.div_ceil(128 * 128);
        if depth > 2048 / Self::STORED_PAGE || mip_resolution.saturating_mul(num_clipmaps) > 2048 {
            return Err(format!(
                "Volume dimensions exceed texture limits at resolution {resolution}"
            ));
        }
        Ok(Self {
            num_clipmaps,
            resolution,
            mip_factor,
            mip_resolution,
            table: [pages, pages, pages * num_clipmaps],
            atlas_pages: [128, 128, depth],
            separate_static,
        })
    }

    /// Include the trilinear filtering border on every page.
    pub fn page_atlas_size(self) -> [u32; 3] {
        self.atlas_pages.map(|v| v * Self::STORED_PAGE)
    }

    /// Allocate half-resolution coverage for the same page indices.
    pub fn coverage_atlas_size(self) -> [u32; 3] {
        self.atlas_pages.map(|v| v * Self::COVERAGE_PAGE)
    }

    /// Size both the free list and the physical indirection index space.
    pub fn max_page_num(self) -> u32 {
        self.atlas_pages.into_iter().product()
    }

    /// Return the shader transition threshold at the coarse mip boundary.
    pub fn mip_transition(self) -> f32 {
        (Self::INFLUENCE + self.mip_factor as f32 / Self::INFLUENCE) / (2. * Self::INFLUENCE)
    }

    /// Assign one staggered slot after the clipmaps updated on every presentation.
    pub fn update_frequency(
        self,
        index: u32,
        settings: FLumenSceneViewSettings,
    ) -> Option<(u32, u32)> {
        if index >= self.num_clipmaps {
            return None;
        }
        let config = settings.global_distance_field;
        let count = if !config.staggered_updates {
            self.num_clipmaps
        } else if settings.fast_camera {
            1
        } else {
            config.updates_per_frame.clamp(1, self.num_clipmaps)
        };
        if index < count - 1 {
            return Some((1, 0));
        }
        let step = 1 << (index + 1 - count);
        Some((
            if index + 1 == self.num_clipmaps {
                step
            } else {
                step * 2
            },
            step - 1,
        ))
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum EGlobalSDFFullRecaptureReason {
    #[default]
    None,
    TooManyUpdateBounds,
    HeightfieldStreaming,
    MeshSdfStreaming,
    NoViewState,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FClipmapUpdateBounds {
    pub center: [f64; 3],
    pub extent: [f64; 3],
    pub extend_by_influence: bool,
}

impl FClipmapUpdateBounds {
    /// Test the gap between opposing faces before adding an influence radius.
    fn distance_squared(self, other: Self) -> f64 {
        let mut distance = 0.;
        for i in 0..3 {
            let separation =
                ((self.center[i] - other.center[i]).abs() - self.extent[i] - other.extent[i])
                    .max(0.);
            distance += separation * separation;
        }
        distance
    }

    /// Limit newly exposed slabs to the current box and pad its six faces for interpolation.
    fn movement(mut self, axis: usize, pages: i64, page_size: f64) -> Option<Self> {
        if pages == 0 {
            return None;
        }
        let width = (pages.unsigned_abs() as f64 * page_size).min(2. * self.extent[axis]);
        let shift = self.extent[axis] - width * 0.5;
        self.center[axis] += if pages > 0 { shift } else { -shift };
        self.extent[axis] = width * 0.5;
        self.extent = self.extent.map(|x| x + page_size * 0.5);
        self.extend_by_influence = false;
        Some(self)
    }

    /// Translate the update primitive while retaining full precision around the current view.
    pub fn shader_rows(self, translation: [f64; 3]) -> [[f32; 4]; 2] {
        let [x, y, z]: [f32; 3] = std::array::from_fn(|i| (self.center[i] + translation[i]) as f32);
        let [ex, ey, ez] = self.extent.map(|v| v as f32);
        [
            [x, y, z, u32::from(self.extend_by_influence) as f32],
            [ex, ey, ez, 0.],
        ]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FGlobalDistanceFieldClipmapParameters {
    pub translated_center_and_extent: [f32; 4],
    pub translated_world_to_uv_add_and_mul: [f32; 4],
    pub mip_translated_world_to_uv_scale: [f32; 4],
    pub mip_translated_world_to_uv_bias: [f32; 4],
}

#[derive(Default)]
pub struct FGlobalDistanceFieldClipmap {
    pub update_bounds: Vec<FClipmapUpdateBounds>,
    pub full_recapture_reason: EGlobalSDFFullRecaptureReason,
    pub center: [f64; 3],
    pub extent: f32,
    pub scroll_offset: [f64; 3],
    pub voxel_size: f32,
}

impl FGlobalDistanceFieldClipmap {
    /// Convert a translated world position to wrapped full-resolution UVs and stacked mip UVs.
    pub fn parameters(
        &self,
        index: u32,
        layout: FGlobalDistanceFieldLayout,
        translation: [f64; 3],
    ) -> Result<FGlobalDistanceFieldClipmapParameters, String> {
        if index >= layout.num_clipmaps || self.extent <= 0. {
            return Err(format!("Uninitialized global field clipmap {index}"));
        }
        let center: [f64; 3] = std::array::from_fn(|i| self.center[i] + translation[i]);
        let size = 2. * f64::from(self.extent);
        let [x, y, z] = center.map(|v| v as f32);
        let [u, v, w]: [f32; 3] =
            std::array::from_fn(|i| ((self.scroll_offset[i] - center[i]) / size + 0.5) as f32);
        let [a, b, c] = center.map(|v| ((size * 0.5 - v) / size) as f32);
        let scale = size.recip() as f32;
        let n = layout.num_clipmaps as f32;
        let res = layout.mip_resolution as f32;
        let min_z = (index as f32 * res + 0.5) / (n * res);
        let max_z = ((index + 1) as f32 * res - 0.5) / (n * res);
        Ok(FGlobalDistanceFieldClipmapParameters {
            translated_center_and_extent: [x, y, z, self.extent],
            translated_world_to_uv_add_and_mul: [u, v, w, scale],
            mip_translated_world_to_uv_scale: [scale, scale, scale / n, min_z],
            mip_translated_world_to_uv_bias: [a, b, (c + index as f32) / n, max_z],
        })
    }
}

#[derive(Default)]
struct FGlobalDistanceFieldCacheState {
    modified: Vec<FClipmapUpdateBounds>,
    deferred_heightfields: bool,
    deferred_meshes: bool,
}

#[derive(Default)]
struct FGlobalDistanceFieldClipmapState {
    cache: [FGlobalDistanceFieldCacheState; 2],
    full_update_origin: [i64; 3],
    partial_update_origin: [i64; 3],
    extent: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct FGlobalDistanceFieldSceneId(pub u64);

#[derive(Clone, Copy)]
pub struct FGlobalDistanceFieldUpdate<'a> {
    pub frame: u64,
    pub scene: FGlobalDistanceFieldSceneId,
    pub settings: FLumenSceneViewSettings,
    pub distance: f32,
    pub origin: [f64; 3],
    pub time: f32,
    pub modified: [&'a [FClipmapUpdateBounds]; 2],
    pub pending_heightfields: &'a [FClipmapUpdateBounds],
    pub pending_mesh_streaming: bool,
    pub force_full: bool,
    pub force_streaming: bool,
}

#[derive(Default)]
pub struct FPersistentGlobalDistanceFieldData {
    pub layout: FGlobalDistanceFieldLayout,
    pub clipmaps: Vec<[FGlobalDistanceFieldClipmap; 2]>,
    settings: FLumenSceneViewSettings,
    states: Vec<FGlobalDistanceFieldClipmapState>,
    scene: Option<FGlobalDistanceFieldSceneId>,
    update_index: u32,
    frame: Option<u64>,
    camera: FGlobalDistanceFieldViewStateData,
    view_origin: [f64; 3],
}

struct FClipmapRegion<'a> {
    bounds: FClipmapUpdateBounds,
    movement: [i64; 3],
    page_size: f64,
    influence_squared: f64,
    partial: bool,
    pending_meshes: bool,
    pending_heightfields: bool,
    force_streaming: bool,
    parent: Option<&'a [FClipmapUpdateBounds]>,
}

impl FGlobalDistanceFieldCacheState {
    /// Collect only changed primitives within the influence band of the current clipmap.
    fn gather(&mut self, region: &FClipmapRegion<'_>, output: &mut FGlobalDistanceFieldClipmap) {
        output.update_bounds.clear();
        output.full_recapture_reason = EGlobalSDFFullRecaptureReason::None;
        let dirty = &mut output.update_bounds;
        for mut bounds in self.modified.drain(..) {
            if bounds.distance_squared(region.bounds) < region.influence_squared {
                bounds.extend_by_influence = true;
                dirty.push(bounds);
            }
        }
        let num_modified = dirty.len();
        if region.partial {
            if let Some(parent) = region.parent {
                dirty.extend_from_slice(parent);
            } else {
                for (axis, pages) in region.movement.into_iter().enumerate() {
                    if let Some(slab) = region.bounds.movement(axis, pages, region.page_size) {
                        dirty.push(slab);
                    }
                }
            }
        }
        if !region.partial || num_modified >= 1024 {
            dirty.clear();
            dirty.push(region.bounds);
            output.full_recapture_reason = EGlobalSDFFullRecaptureReason::TooManyUpdateBounds;
        }
    }

    /// Defer full recapture until both kinds of streaming have reached a usable state.
    fn recapture(
        &mut self,
        region: &FClipmapRegion<'_>,
        allow: bool,
        output: &mut FGlobalDistanceFieldClipmap,
    ) -> bool {
        self.deferred_heightfields |= region.pending_heightfields;
        let ready = allow && !region.pending_heightfields && !region.pending_meshes;
        if region.force_streaming || ((self.deferred_heightfields || self.deferred_meshes) && ready)
        {
            output.update_bounds.clear();
            output.update_bounds.push(region.bounds);
            output.full_recapture_reason = if self.deferred_meshes {
                EGlobalSDFFullRecaptureReason::MeshSdfStreaming
            } else {
                EGlobalSDFFullRecaptureReason::HeightfieldStreaming
            };
            self.deferred_meshes = false;
            self.deferred_heightfields = false;
            return true;
        }
        false
    }
}

impl FPersistentGlobalDistanceFieldData {
    /// Avoid processing the same view family's pending streaming and residency twice.
    pub(super) fn has_updated(&self, frame: u64) -> bool {
        self.frame == Some(frame)
    }
    /// Apply pending GPU streaming feedback to the cache layer that owns the object.
    pub fn notify_mesh_streaming(
        &mut self,
        clipmap: u32,
        mostly_static: bool,
    ) -> Result<(), String> {
        let state = self
            .states
            .get_mut(clipmap as usize)
            .ok_or_else(|| format!("Unknown streaming clipmap {clipmap}"))?;
        let layer = usize::from(!mostly_static || !self.layout.separate_static);
        state.cache[layer].deferred_meshes = true;
        Ok(())
    }

    /// Schedule clipmap work once per view family, retaining all deferred primitive edits.
    pub fn update(&mut self, input: FGlobalDistanceFieldUpdate<'_>) -> Result<(), String> {
        if !input.origin.into_iter().all(f64::is_finite)
            || !input.time.is_finite()
            || !input.distance.is_finite()
        {
            return Err("Invalid global field camera or view distance".into());
        }
        let layout = FGlobalDistanceFieldLayout::new(input.settings, input.distance)
            .map_err(|e| format!("Size global field: {e}"))?;
        let reset = self.layout != layout || self.scene != Some(input.scene);
        if !reset
            && self.frame == Some(input.frame)
            && input.settings == self.settings
            && !input.force_full
            && !input.force_streaming
        {
            return Ok(());
        }
        if reset {
            self.camera = Default::default();
            self.states.clear();
            self.clipmaps.clear();
            self.states
                .resize_with(layout.num_clipmaps as usize, Default::default);
            self.clipmaps
                .resize_with(layout.num_clipmaps as usize, Default::default);
            self.layout = layout;
            self.scene = Some(input.scene);
        }
        if self.frame != Some(input.frame) {
            self.update_index = (self.update_index + 1) % 129;
        }
        self.frame = Some(input.frame);
        self.settings = input.settings;
        let view = self.camera.update(
            input.settings,
            input.origin,
            input.time,
            input.distance,
            false,
        );
        let config = input.settings.global_distance_field;
        self.view_origin = view.origin;
        let mut streamed = None;
        for (index, (pair, state)) in self.clipmaps.iter_mut().zip(&mut self.states).enumerate() {
            let level = index as u32;
            let extent = clipmap_extent(input.settings, level as i32);
            for (kind, changed) in input.modified.iter().enumerate() {
                let layer = if layout.separate_static { kind } else { 1 };
                state.cache[layer].modified.extend_from_slice(changed);
            }
            for cache in pair.iter_mut() {
                cache.update_bounds.clear();
                cache.full_recapture_reason = EGlobalSDFFullRecaptureReason::None;
            }
            let force = reset || input.force_full || config.force_full || state.extent != extent;
            let scheduled = layout
                .update_frequency(level, input.settings)
                .is_some_and(|(freq, phase)| self.update_index % freq == phase);
            if !(force || config.update && scheduled) {
                continue;
            }
            let mut origin = view.origin;
            if input.settings.update_view_origin {
                let limit = 0.75 * extent;
                origin = std::array::from_fn(|i| {
                    input.origin[i]
                        + f64::from((self.camera.velocity_offset[i] as f32).clamp(-limit, limit))
                });
            }
            let voxel_size = 2. * extent / layout.resolution as f32;
            let page_size = f64::from(voxel_size * FGlobalDistanceFieldLayout::PAGE as f32);
            let grid = origin.map(|p| (p / page_size + 0.5).floor() as i64);
            let center = grid.map(|x| x as f64 * page_size);
            let bounds = FClipmapUpdateBounds {
                center,
                extent: [f64::from(extent); 3],
                extend_by_influence: false,
            };
            let partial = config.partial_updates && !force;
            if !partial {
                state.full_update_origin = grid
            }
            let wrap = i64::from(layout.table[0]);
            let scroll_offset = std::array::from_fn(|i| {
                (grid[i].saturating_sub(state.full_update_origin[i]) % wrap) as f64 * page_size
            });
            let influence = voxel_size * FGlobalDistanceFieldLayout::INFLUENCE;
            let pending_heightfields = input
                .pending_heightfields
                .iter()
                .any(|b| b.distance_squared(bounds) == 0.);
            let movement =
                std::array::from_fn(|i| grid[i].saturating_sub(state.partial_update_origin[i]));
            for (layer, cache) in state
                .cache
                .iter_mut()
                .enumerate()
                .skip(usize::from(!layout.separate_static))
            {
                let (parents, rest) = pair.split_at_mut(layer);
                let output = &mut rest[0];
                output.center = center;
                output.scroll_offset = scroll_offset;
                output.extent = extent;
                output.voxel_size = voxel_size;
                let region = FClipmapRegion {
                    bounds,
                    movement,
                    page_size,
                    influence_squared: f64::from(influence * influence),
                    partial,
                    pending_meshes: input.pending_mesh_streaming,
                    pending_heightfields,
                    force_streaming: input.force_streaming,
                    parent: parents
                        .first()
                        .filter(|_| layout.separate_static)
                        .map(|v| v.update_bounds.as_slice()),
                };
                cache.gather(&region, output);
                if cache.recapture(&region, streamed.is_none_or(|i| i == index), output) {
                    streamed = Some(index);
                }
            }
            state.partial_update_origin = grid;
            state.extent = extent;
        }
        Ok(())
    }

    /// Share the clipmap camera with surface cache culling without advancing velocity twice.
    pub fn card_view(&self, hardware_culling: bool) -> Option<FLumenSceneView> {
        self.frame?;
        let distance = if hardware_culling {
            self.settings.culling_radius()
        } else {
            self.clipmaps.last()?[1].extent
        };
        Some(FLumenSceneView {
            origin: self.view_origin,
            max_card_distance: distance,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct FPageUpdateTile(u32);

impl FPageUpdateTile {
    /// Encode a page or culling cell using the three byte coordinates of the dispatch list.
    fn new([x, y, z]: [u32; 3]) -> Self {
        Self(x | (y << 8) | (z << 16))
    }

    /// Decode local coordinates before applying the clipmap's toroidal address transform.
    pub fn coord(self) -> [u32; 3] {
        [self.0 & 255, (self.0 >> 8) & 255, (self.0 >> 16) & 255]
    }
}

#[derive(Default)]
pub struct FGlobalDistanceFieldUpdateTiles {
    pub culling: Vec<FPageUpdateTile>,
    pub pages: Vec<FPageUpdateTile>,
}

#[derive(Clone, Copy)]
struct FTileGrid {
    scale: f32,
    bias: f32,
    extent: f32,
}

impl FTileGrid {
    /// Compute the translated tile origin and include both borders in the culling box.
    fn new(
        clip: &FGlobalDistanceFieldClipmap,
        resolution: u32,
        atlas_width: u32,
        voxels: u32,
    ) -> Self {
        let diameter = f64::from(clip.extent) * 2.;
        let scale = diameter / f64::from(resolution);
        let bias = 0.5 * scale - f64::from(clip.extent);
        Self {
            scale: scale as f32,
            bias: bias as f32,
            extent: (0.5 * diameter / f64::from(voxels) * f64::from(atlas_width)) as f32,
        }
    }

    /// Evaluate a grid point relative to the snapped clipmap center.
    fn center(self, coord: [u32; 3]) -> [f32; 3] {
        coord.map(|n| n as f32 * self.scale + self.bias)
    }

    /// Test a modified box against one page or one culling cell in shader precision.
    fn overlaps(self, center: [f32; 3], rows: &[[f32; 4]; 2], influence_squared: f32) -> bool {
        let [dx, dy, dz]: [f32; 3] = std::array::from_fn(|i| {
            ((center[i] - rows[0][i]).abs() - (rows[1][i] + self.extent)).max(0.)
        });
        let distance = dx * dx + dy * dy + dz * dz;
        distance
            <= if rows[0][3] > 0. {
                influence_squared
            } else {
                0.
            }
    }
}

impl FGlobalDistanceFieldUpdateTiles {
    /// Materialize the same active culling cells and local page masks as the indirect grid pass.
    pub fn build(
        &mut self,
        clip: &FGlobalDistanceFieldClipmap,
        layout: FGlobalDistanceFieldLayout,
    ) -> Result<(), String> {
        self.pages.clear();
        self.culling.clear();
        if clip.update_bounds.is_empty() {
            return Ok(());
        }
        let side = layout.table[0];
        if side == 0 || side > 256 || !side.is_multiple_of(4) {
            return Err(format!("Unsupported page grid width {side}"));
        }
        let coarse = side / 4;
        let cull = FTileGrid::new(clip, coarse, 32, layout.resolution);
        let page = FTileGrid::new(clip, side, 8, layout.resolution);
        let influence = (4. * clip.voxel_size).powi(2);
        let rows = clip
            .update_bounds
            .iter()
            .map(|b| b.shader_rows(clip.center.map(|v| -v)))
            .collect::<Vec<_>>();
        let mut candidates = Vec::with_capacity(rows.len().min(511));
        for index in 0..coarse.pow(3) {
            let group = [
                index % coarse,
                index / coarse % coarse,
                index / (coarse * coarse),
            ];
            let center = cull.center(group);
            candidates.clear();
            candidates.extend(
                rows.iter()
                    .filter(|r| cull.overlaps(center, r, influence))
                    .take(511),
            );
            if candidates.is_empty() {
                continue;
            }
            let mut mask = 0u64;
            for lane in 0..64 {
                let local = Self::thread(group, lane);
                let point = page.center(local);
                if candidates
                    .iter()
                    .any(|r| page.overlaps(point, r, influence))
                {
                    mask |= 1 << lane;
                }
            }
            if mask != 0 {
                self.culling.push(FPageUpdateTile::new(group));
                while mask != 0 {
                    let lane = mask.trailing_zeros();
                    self.pages
                        .push(FPageUpdateTile::new(Self::thread(group, lane)));
                    mask &= mask - 1;
                }
            }
        }
        Ok(())
    }

    /// Map a lane within the shared 64-bit page mask to its global page coordinate.
    fn thread(group: [u32; 3], lane: u32) -> [u32; 3] {
        [
            group[0] * 4 + (lane & 3),
            group[1] * 4 + ((lane >> 2) & 3),
            group[2] * 4 + (lane >> 4),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct FGlobalDistanceFieldPageId(u32);

impl FGlobalDistanceFieldPageId {
    /// Convert a physical ID into the fixed 128 by 128 atlas stack.
    pub fn atlas_offset(self) -> [u32; 3] {
        [self.0 & 127, (self.0 >> 7) & 127, self.0 >> 14]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct FGlobalDistanceFieldPage(u32);

impl FGlobalDistanceFieldPage {
    const INVALID: Self = Self(u32::MAX);
    const COVERAGE: u32 = 1 << 31;

    /// Encode the page index without an optional coverage lookup.
    fn new(id: FGlobalDistanceFieldPageId) -> Self {
        Self(id.0 & 0x00ff_ffff)
    }

    /// Decode only valid page table entries.
    pub fn id(self) -> Option<FGlobalDistanceFieldPageId> {
        (self != Self::INVALID).then_some(FGlobalDistanceFieldPageId(self.0 & 0x00ff_ffff))
    }

    /// Test whether a page contains coverage samples below one.
    pub fn has_coverage(self) -> bool {
        self != Self::INVALID && self.0 & Self::COVERAGE != 0
    }

    /// Resolve normalized atlas addresses including the half-texel footprint at both resolutions.
    pub fn atlas_uv(
        self,
        layout: FGlobalDistanceFieldLayout,
        uv: [f32; 3],
    ) -> Option<[[f32; 3]; 2]> {
        let offset = self.id()?.atlas_offset();
        let local = uv.map(|x| {
            let p = x * layout.table[0] as f32;
            p - p.floor()
        });
        Some([8, 4].map(|size| {
            std::array::from_fn(|i| {
                let texel = (offset[i] * size) as f32 + local[i] * (size - 1) as f32 + 0.5;
                texel / (size * layout.atlas_pages[i]) as f32
            })
        }))
    }
}

struct FGlobalDistanceFieldPageData {
    distance: [u8; 512],
    coverage: [u8; 64],
    grid: [FObjectGridCell; 64],
}

impl FGlobalDistanceFieldPageData {
    /// Allocate sparse page payloads only when referenced by a clipmap.
    fn empty() -> Self {
        Self {
            distance: [255; 512],
            coverage: [255; 64],
            grid: [FObjectGridCell::default(); 64],
        }
    }

    /// Recover a signed world-space distance from a normalized byte.
    fn decode(&self, index: usize, influence: f32) -> f32 {
        (f32::from(self.distance[index]) / 255. * 2. - 1.) * influence
    }

    /// Quantize a composed signed distance after the parent has been folded in.
    fn encode(&mut self, index: usize, distance: f32, influence: f32) {
        self.distance[index] =
            ((distance / (2. * influence) + 0.5).clamp(0., 1.) * 255.).round_ties_even() as u8;
    }
}

#[derive(Default)]
pub struct FGlobalDistanceFieldAtlas {
    layout: FGlobalDistanceFieldLayout,
    scene: Option<FGlobalDistanceFieldSceneId>,
    layers: [Vec<FGlobalDistanceFieldPage>; 2],
    combined: Vec<FGlobalDistanceFieldPage>,
    available: Vec<FGlobalDistanceFieldPageId>,
    retired: Vec<FGlobalDistanceFieldPageId>,
    data: std::collections::HashMap<FGlobalDistanceFieldPageId, Box<FGlobalDistanceFieldPageData>>,
    volumes: Vec<FGlobalDistanceFieldMip>,
    seed: Vec<f32>,
    temp: Vec<u8>,
}

#[derive(Default, Debug, Clone, Copy)]
pub struct FGlobalDistanceFieldStats {
    pub tested_pages: u32,
    pub composed_pages: u32,
    pub allocated: u32,
    pub returned: u32,
    pub overflow: u32,
    pub streaming_mask: u32,
}

impl FGlobalDistanceFieldAtlas {
    /// Invalidate all layer mappings when a new scene or a different layout becomes active.
    fn initialize(&mut self, state: &FPersistentGlobalDistanceFieldData) {
        if self.layout == state.layout && self.scene == state.scene {
            return;
        }
        self.layout = state.layout;
        self.scene = state.scene;
        let count = self.layout.table.into_iter().product::<u32>() as usize;
        let empty = FGlobalDistanceFieldPage::INVALID;
        self.layers = [
            vec![
                empty;
                if self.layout.separate_static {
                    count
                } else {
                    0
                }
            ],
            vec![empty; count],
        ];
        self.combined = vec![empty; count];
        self.available = (0..self.layout.max_page_num())
            .rev()
            .map(FGlobalDistanceFieldPageId)
            .collect();
        self.retired.clear();
        self.data.clear();
        self.volumes.clear();
        self.volumes
            .resize_with(self.layout.num_clipmaps as usize, Default::default);
    }

    /// Translate a wrapped volume coordinate to a linear index in the stacked indirection texture.
    fn address(&self, index: u32, uv: [f32; 3]) -> usize {
        let size = self.layout.table[0];
        let [x, y, z] = uv.map(|v| ((v.clamp(0., 1.) * size as f32) as u32).min(size - 1));
        ((((index * size + z) * size) + y) * size + x) as usize
    }

    /// Read the combined indirection for one clipmap in normalized volume space.
    pub fn page(&self, index: u32, uv: [f32; 3]) -> Option<FGlobalDistanceFieldPage> {
        if index >= self.layout.num_clipmaps || !uv.into_iter().all(f32::is_finite) {
            return None;
        }
        let page = self.combined[self.address(index, uv)];
        page.id().map(|_| page)
    }

    /// Resolve a physical page to the distance and coverage blocks for atlas upload.
    pub fn payload(&self, id: FGlobalDistanceFieldPageId) -> Option<(&[u8; 512], &[u8; 64])> {
        self.data.get(&id).map(|v| (&v.distance, &v.coverage))
    }

    /// Keep existing pages resident and defer released slots until after all allocations.
    fn allocate(
        &mut self,
        layer: usize,
        address: usize,
        active: bool,
        stats: &mut FGlobalDistanceFieldStats,
    ) -> Option<FGlobalDistanceFieldPageId> {
        stats.tested_pages += 1;
        let entry = &mut self.layers[layer][address];
        match (entry.id(), active) {
            (None, true) => {
                if let Some(id) = self.available.pop() {
                    *entry = FGlobalDistanceFieldPage::new(id);
                    stats.allocated += 1;
                } else {
                    stats.overflow += 1
                }
            }
            (Some(id), false) => {
                self.retired.push(id);
                *entry = FGlobalDistanceFieldPage::INVALID;
                stats.returned += 1;
            }
            _ => {}
        }
        let local = *entry;
        if layer == 1 {
            self.combined[address] = if local.id().is_none() && self.layout.separate_static {
                self.layers[0][address]
            } else {
                local
            };
        }
        local.id()
    }

    /// Publish returned IDs together once the allocation pass has stopped reading the free list.
    fn recycle(&mut self) {
        for id in self.retired.drain(..) {
            self.data.remove(&id);
            self.available.push(id);
        }
    }
}

use crate::distance_field_object_management::FDistanceFieldObjectData;
use crate::distance_field_streaming::FDistanceFieldSceneExtension;

#[derive(Clone, Copy)]
struct FCulledDistanceFieldObject<'a> {
    object: &'a FDistanceFieldObjectData,
    center: [f32; 3],
    extent: [f32; 3],
}

impl<'a> FCulledDistanceFieldObject<'a> {
    /// Apply mobility, visibility, size and influence tests before building the culling grid.
    fn new(
        object: &'a FDistanceFieldObjectData,
        pass: &FGlobalDistanceFieldPass<'_>,
    ) -> Option<Self> {
        let [x, y, z, bits] = object.bounds[2];
        let flags = bits.to_bits();
        if (pass.layout.separate_static && (flags & 1) as usize != pass.layer) || flags & 48 == 0 {
            return None;
        }
        if flags & 8 == 0 && (x * x + y * y + z * z).sqrt() <= pass.min_radius {
            return None;
        }
        let result = Self {
            object,
            center: object.translated_center(pass.clip.center),
            extent: [x, y, z],
        };
        (result.distance_squared([0.; 3], pass.clip.extent) < pass.influence_squared)
            .then_some(result)
    }

    /// Cull in translated space using the unpadded object bounds.
    fn distance_squared(&self, center: [f32; 3], extent: f32) -> f32 {
        let [x, y, z]: [f32; 3] = std::array::from_fn(|i| {
            ((self.center[i] - center[i]).abs() - (self.extent[i] + extent)).max(0.)
        });
        x * x + y * y + z * z
    }
}

struct FGlobalDistanceFieldPass<'a> {
    clip: &'a FGlobalDistanceFieldClipmap,
    layout: FGlobalDistanceFieldLayout,
    level: u32,
    layer: usize,
    min_radius: f32,
    expected_objects: usize,
    influence: f32,
    influence_squared: f32,
    grid: FTileGrid,
    cull: FTileGrid,
    transform: [f32; 4],
    streaming_threshold: Option<f32>,
    fields: &'a FDistanceFieldSceneExtension,
}

impl<'a> FGlobalDistanceFieldPass<'a> {
    /// Derive the page and object grid transforms from the same snapped box.
    fn new(
        state: &'a FPersistentGlobalDistanceFieldData,
        level: u32,
        layer: usize,
        fields: &'a FDistanceFieldSceneExtension,
    ) -> Result<Self, String> {
        let clip = &state.clipmaps[level as usize][layer];
        let layout = state.layout;
        let side = layout.table[0];
        let influence = clip.voxel_size * FGlobalDistanceFieldLayout::INFLUENCE;
        let transform = clip
            .parameters(level, layout, clip.center.map(|v| -v))
            .map_err(|e| format!("Translate clipmap {level}: {e}"))?
            .translated_world_to_uv_add_and_mul;
        Ok(Self {
            clip,
            layout,
            level,
            layer,
            fields,
            expected_objects: state
                .settings
                .global_distance_field
                .average_objects_per_cell as usize,
            streaming_threshold: (layer == 0
                && level < 2
                && state.settings.global_distance_field.recache_streaming)
                .then(|| {
                    state.settings.global_distance_field.streaming_min_radius() * clip.voxel_size
                }),

            min_radius: state
                .settings
                .global_distance_field
                .min_mesh_sdf_radius(clip.voxel_size, state.settings.fast_camera),
            influence,
            influence_squared: influence * influence,
            grid: FTileGrid::new(clip, side, 8, layout.resolution),
            cull: FTileGrid::new(clip, side / 4, 32, layout.resolution),
            transform,
        })
    }

    /// Wrap each page center after adding the accumulated partial update displacement.
    fn uv(&self, point: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|i| {
            let p = point[i] * self.transform[3] + self.transform[i];
            p - p.floor()
        })
    }

    /// Reconstruct world space without truncating a large-world clipmap center.
    fn position(&self, point: [f32; 3]) -> [f64; 3] {
        std::array::from_fn(|i| self.clip.center[i] + f64::from(point[i]))
    }

    /// Reject pages entirely outside the influence band or buried deep inside an occluder.
    fn occupied(
        &self,
        point: [f32; 3],
        objects: &[FCulledDistanceFieldObject<'_>],
    ) -> Result<bool, String> {
        let extent = self.clip.voxel_size * 3.5;
        let radius = (3. * extent * extent).sqrt();
        let limit = self.influence + radius + 0.5;
        let mut nearest = limit;
        let world = self.position(point);
        for item in objects {
            if item.distance_squared(point, extent) < self.influence_squared {
                let distance = self
                    .fields
                    .distance_to_nearest_surface_for_object(item.object, world, limit)
                    .map_err(|e| format!("Check page at {world:?}: {e}"))?;
                nearest = nearest.min(distance);
            }
        }
        Ok(nearest + radius >= -self.influence && nearest - radius <= self.influence)
    }

    /// Evaluate eight cubed samples, keeping the positive border shared with adjacent pages.
    fn compose(
        &self,
        tile: FPageUpdateTile,
        objects: &[FCulledDistanceFieldObject<'_>],
        parent: Option<&FGlobalDistanceFieldPageData>,
    ) -> Result<FGlobalDistanceFieldPageData, String> {
        let mut data = FGlobalDistanceFieldPageData::empty();
        let base = tile.coord().map(|v| v * 7);
        let scale = self.clip.voxel_size;
        let bias = scale * 0.5 - self.clip.extent;
        let band = scale * 0.5 * 8.;
        let mut candidates: Vec<&FCulledDistanceFieldObject<'_>> =
            Vec::with_capacity(objects.len().min(511));
        for group in 0..8 {
            let group_coord = [group & 1, (group >> 1) & 1, group >> 2];
            let offset = group_coord.map(|n| 4 * n);
            let center =
                std::array::from_fn(|i| ((base[i] + offset[i]) as f32 + 1.) * scale + bias);
            candidates.clear();
            for chunk in objects.chunks(511) {
                candidates.extend(chunk.iter().filter(|item| {
                    item.distance_squared(center, scale * 2.) < self.influence_squared
                }));
            }
            for lane in 0..64 {
                let local = FGlobalDistanceFieldUpdateTiles::thread(group_coord, lane);
                let [x, y, z] = local.map(|v| v as usize);
                let index = x + 8 * (y + 8 * z);
                let point =
                    std::array::from_fn(|i| ((base[i] + local[i]) as f32 - 0.5) * scale + bias);
                let world = self.position(point);
                let mut nearest = self.influence;
                let mut coverage = [false; 2];
                for item in &candidates {
                    let limit = self.influence.min(nearest.max(band));
                    let distance = self
                        .fields
                        .distance_to_nearest_surface_for_object(item.object, world, limit)
                        .map_err(|e| format!("Composite page {tile:?} voxel {index}: {e}"))?;
                    nearest = nearest.min(distance);
                    if distance.abs() < band {
                        coverage[usize::from(item.object.data[4][3] < 0.)] = true;
                    }
                }
                let cell = (x >> 1) + 4 * ((y >> 1) + 4 * (z >> 1));
                if let Some(source) = parent {
                    let distance = source.decode(index, self.influence);
                    nearest = nearest.min(distance);
                    if distance.abs() < band {
                        coverage[usize::from(source.coverage[cell] < 128)] = true;
                    }
                }
                data.encode(index, nearest, self.influence);
                if (x | y | z) & 1 == 0 && coverage == [false, true] {
                    data.coverage[cell] = 0
                }
            }
        }
        self.build_object_grid(&mut data, base, objects, parent)
            .map_err(|e| format!("Build object grid for tile {tile:?}: {e}"))?;
        Ok(data)
    }
}

impl FGlobalDistanceFieldAtlas {
    /// Apply updated clipmaps in cache order so movable geometry can inherit static distances.
    pub fn update(
        &mut self,
        state: &FPersistentGlobalDistanceFieldData,
        fields: &FDistanceFieldSceneExtension,
        objects: &[FDistanceFieldObjectData],
    ) -> Result<FGlobalDistanceFieldStats, String> {
        if state.frame.is_none() {
            return Err("Global field view has not been updated".into());
        }
        self.initialize(state);
        let mut tiles = FGlobalDistanceFieldUpdateTiles::default();
        let mut stats = FGlobalDistanceFieldStats::default();
        for layer in usize::from(!state.layout.separate_static)..2 {
            for level in 0..state.layout.num_clipmaps {
                let clip = &state.clipmaps[level as usize][layer];
                if clip.update_bounds.is_empty() {
                    continue;
                }
                let pass = FGlobalDistanceFieldPass::new(state, level, layer, fields)
                    .map_err(|e| format!("Create global field pass: {e}"))?;
                tiles
                    .build(clip, state.layout)
                    .map_err(|e| format!("Build update grid {level}: {e}"))?;
                if let Err(e) = self.update_pages(&pass, &tiles, objects, &mut stats) {
                    *self = Self::default();
                    return Err(format!(
                        "Update global field layer {layer} level {level}: {e}"
                    ));
                }
            }
            self.recycle();
        }
        for (level, pair) in state.clipmaps.iter().enumerate() {
            if !pair[1].update_bounds.is_empty() {
                self.propagate_mip(level as u32, &pair[1])
            }
        }
        Ok(stats)
    }

    /// Reuse each culling cell's object list across its contiguous page dispatch.
    fn update_pages(
        &mut self,
        pass: &FGlobalDistanceFieldPass<'_>,
        tiles: &FGlobalDistanceFieldUpdateTiles,
        objects: &[FDistanceFieldObjectData],
        stats: &mut FGlobalDistanceFieldStats,
    ) -> Result<(), String> {
        let visible = objects
            .iter()
            .filter_map(|obj| FCulledDistanceFieldObject::new(obj, pass))
            .collect::<Vec<_>>();
        if let Some(min_radius) = pass.streaming_threshold
            && visible.iter().any(|item| {
                item.extent.into_iter().map(|x| x * x).sum::<f32>().sqrt() > min_radius
                    && pass.fields.resident_mips(item.object.asset) == Some(1)
            })
        {
            stats.streaming_mask |= 1 << pass.level;
        }
        let mut cell = None;
        let mut candidates = Vec::with_capacity(visible.len().min(pass.expected_objects));
        for &tile in &tiles.pages {
            let group = tile.coord().map(|v| v / 4);
            if cell != Some(group) {
                let center = pass.cull.center(group);
                candidates.clear();
                candidates.extend(visible.iter().copied().filter(|item| {
                    item.distance_squared(center, pass.cull.extent) <= pass.influence_squared
                }));
                cell = Some(group);
            }
            let center = pass.grid.center(tile.coord());
            let address = self.address(pass.level, pass.uv(center));
            let occupied = pass
                .occupied(center, &candidates)
                .map_err(|e| format!("Test page {tile:?}: {e}"))?;
            let Some(id) = self.allocate(pass.layer, address, occupied, stats) else {
                continue;
            };
            let parent = if pass.layer == 1 && self.layout.separate_static {
                self.layers[0][address]
                    .id()
                    .and_then(|key| self.data.get(&key))
                    .map(Box::as_ref)
            } else {
                None
            };
            let block = pass
                .compose(tile, &candidates, parent)
                .map_err(|e| format!("Write physical page {id:?}: {e}"))?;
            if block.coverage.contains(&0) {
                self.layers[pass.layer][address].0 |= FGlobalDistanceFieldPage::COVERAGE
            } else {
                self.layers[pass.layer][address].0 &= !FGlobalDistanceFieldPage::COVERAGE
            }
            if pass.layer == 1 {
                self.combined[address] = self.layers[pass.layer][address]
            }
            self.data.insert(id, Box::new(block));
            stats.composed_pages += 1;
        }
        Ok(())
    }
}

impl FGlobalDistanceFieldPageData {
    /// Filter a sparse block using the duplicated positive border at the high edge.
    fn sample(&self, local: [f32; 3]) -> f32 {
        Self::trilinear(&self.distance, 8, local.map(|v| v * 7.))
    }

    /// Interpolate normalized volume bytes at texel-center coordinates.
    fn trilinear(data: &[u8], side: usize, xyz: [f32; 3]) -> f32 {
        let [x, y, z] = xyz.map(|v| (v as usize).min(side - 1));
        let [dx, dy, dz] = [x, y, z].map(|v| usize::from(v + 1 < side));
        let [fx, fy, fz] = xyz.map(f32::fract);
        let base = x + side * (y + side * z);
        let linear = |a: f32, b: f32, t: f32| a + t * (b - a);
        let row = |i: usize| linear(f32::from(data[i]), f32::from(data[i + dx]), fx);
        let plane = |i| linear(row(i), row(i + side * dy), fy);
        linear(plane(base), plane(base + side * side * dz), fz) / 255.
    }
}

impl FGlobalDistanceFieldAtlas {
    /// Follow the combined page table and sample a wrapped clipmap in normalized units.
    fn sample_clipmap(&self, index: u32, uv: [f32; 3]) -> f32 {
        let uv = uv.map(|x| (x - x.floor()).fract());
        let Some(id) = self.page(index, uv).and_then(FGlobalDistanceFieldPage::id) else {
            return 1.;
        };
        let Some(block) = self.data.get(&id) else {
            return 1.;
        };
        block.sample(uv.map(|x| (x * self.layout.table[0] as f32).fract()))
    }

    /// Find the finest containing clipmap with a nonsaturated distance value.
    pub fn distance_to_nearest_surface(&self, position: [f64; 3]) -> f32 {
        let mut distance = 1e10;
        for (index, volume) in self.volumes.iter().enumerate() {
            let inside = volume.interior(position);
            let half = volume.extent / self.layout.resolution as f32;
            distance = 2. * FGlobalDistanceFieldLayout::INFLUENCE * half;
            if inside <= half {
                continue;
            }
            let uv = volume.uv(position);
            let value = self.sample_clipmap(index as u32, uv);
            if value < 1. {
                return (value * 2. - 1.) * distance;
            }
        }
        distance
    }

    /// Read the packed coarse volume for one clipmap without touching adjacent slices.
    pub fn coarse_mip(&self, level: u32) -> Option<&[u8]> {
        self.volumes
            .get(level as usize)
            .map(|clip| clip.values.as_slice())
    }

    /// Ping-pong five times with a full-resolution page lookup only in the first pass.
    fn propagate_mip(&mut self, level: u32, clip: &FGlobalDistanceFieldClipmap) {
        let side = self.layout.mip_resolution as usize;
        let count = side.pow(3);
        let index = level as usize;
        let mut volume = std::mem::take(&mut self.volumes[index]);
        volume.center = clip.center;
        volume.extent = clip.extent;
        let diameter = 2. * clip.extent;
        let scroll = clip.scroll_offset.map(|x| x as f32 / diameter);
        let [x, y, z] = clip
            .scroll_offset
            .map(|x| (x / f64::from(diameter) + 0.5) as f32);
        volume.transform = [x, y, z, 1. / diameter];
        let scale = 1. / self.layout.mip_factor as f32;
        let bias = 0.5 - 0.5 * scale;
        let inv = 1. / side as f32;
        let mut seed = std::mem::take(&mut self.seed);
        seed.clear();
        seed.reserve(count);
        for n in 0..count {
            let coord = [n % side, n / side % side, n / (side * side)];
            let uv = std::array::from_fn(|axis| (coord[axis] as f32 + 0.5) * inv + scroll[axis]);
            let value = self.sample_clipmap(level, uv);
            seed.push(if value < 1. { value * scale + bias } else { 1. });
        }
        volume.values.resize(count, 255);
        self.temp.resize(count, 255);
        FGlobalDistanceFieldMip::propagate(side, &mut volume.values, |i| seed[i]);
        self.seed = seed;
        for _ in 0..2 {
            FGlobalDistanceFieldMip::propagate(side, &mut self.temp, |i| {
                f32::from(volume.values[i]) / 255.
            });
            FGlobalDistanceFieldMip::propagate(side, &mut volume.values, |i| {
                f32::from(self.temp[i]) / 255.
            });
        }
        self.volumes[index] = volume;
    }
}

#[derive(Default)]
struct FGlobalDistanceFieldMip {
    values: Vec<u8>,
    center: [f64; 3],
    extent: f32,
    transform: [f32; 4],
}

impl FGlobalDistanceFieldMip {
    /// Keep the shader's exact middle-component selection for ties between axes.
    fn eikonal(center: f32, [x, y, z]: [f32; 3]) -> f32 {
        let lo = x.min(y).min(z);
        let hi = x.max(y).max(z);
        let mid = if x != lo && x != hi {
            x
        } else if y != lo && y != hi {
            y
        } else {
            z
        };
        let step = 1. / (2. * FGlobalDistanceFieldLayout::INFLUENCE);
        let sum = lo + mid;
        let squares = lo * lo + mid * mid;
        let pair = 0.5 * (sum + (sum * sum - 2. * (squares - step * step)).sqrt());
        let sum = sum + hi;
        let squares = squares + hi * hi;
        let triple = (1. / 3.) * (sum + (sum * sum - 3. * (squares - step * step)).sqrt());
        center.min(lo + step).min(pair).min(triple)
    }

    /// Clamp neighbors inside the current level and quantize after each propagation dispatch.
    fn propagate(side: usize, dst: &mut [u8], read: impl Fn(usize) -> f32) {
        for (i, out) in dst.iter_mut().enumerate() {
            let center = read(i);
            let adjacent = [1, side, side * side].map(|stride| {
                let p = (i / stride) % side;
                let left = if p == 0 { center } else { read(i - stride) };
                let right = if p + 1 == side {
                    center
                } else {
                    read(i + stride)
                };
                left.min(right)
            });
            let nearest = Self::eikonal(center, adjacent);
            *out = (nearest.clamp(0., 1.) * 255.).round_ties_even() as u8;
        }
    }
}

impl FGlobalDistanceFieldMip {
    /// Compute the distance to the nearest clipmap face in translated space.
    fn interior(&self, point: [f64; 3]) -> f32 {
        let relative: [f32; 3] = std::array::from_fn(|i| (point[i] - self.center[i]) as f32);
        self.extent - relative.into_iter().map(f32::abs).fold(0., f32::max)
    }

    /// Wrap the translated location after adding the scroll-dependent offset.
    fn uv(&self, point: [f64; 3]) -> [f32; 3] {
        std::array::from_fn(|i| {
            let p = (point[i] - self.center[i]) as f32 * self.transform[3] + self.transform[i];
            (p - p.floor()).fract()
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FDistanceFieldAOParameters {
    pub num_steps: u32,
    pub step_distance: f32,
    pub step_scale: f32,
    pub distance_bias: f32,
    pub max_distance: f32,
}

impl FGlobalDistanceFieldAtlas {
    /// Probe both sides of each axis using half a voxel in virtual texture coordinates.
    fn page_central_diff(&self, index: u32, uv: [f32; 3]) -> [f32; 3] {
        let half = 0.5 / self.layout.resolution as f32;
        std::array::from_fn(|i| {
            let mut left = uv;
            let mut right = uv;
            left[i] -= half;
            right[i] += half;
            self.sample_clipmap(index, right) - self.sample_clipmap(index, left)
        })
    }

    /// Recover a surface normal when all sampled axes have sufficient variation.
    pub fn surface_normal(&self, point: [f64; 3], index: u32, fallback: [f32; 3]) -> [f32; 3] {
        let Some(volume) = self.volumes.get(index as usize) else {
            return fallback;
        };
        let gradient = self.page_central_diff(index, volume.uv(point));
        let length = gradient.into_iter().map(|v| v * v).sum::<f32>().sqrt();
        if length > 0.001 {
            gradient.map(|v| v / length)
        } else {
            fallback
        }
    }

    /// Return the legacy gradient scale from the first valid, unclipped narrow band.
    pub fn distance_field_gradient(&self, point: [f64; 3]) -> [f32; 3] {
        let texel = 1. / self.layout.resolution as f32;
        for (index, volume) in self.volumes.iter().enumerate() {
            let half = volume.extent * texel;
            if volume.interior(point) < half {
                continue;
            }
            let uv = volume.uv(point);
            if self.sample_clipmap(index as u32, uv) < 0.9 {
                let influence = FGlobalDistanceFieldLayout::INFLUENCE * 2. * half;
                let legacy = 128. * texel;
                return self
                    .page_central_diff(index as u32, uv)
                    .map(|v| 2. * influence * v / (volume.extent * legacy));
            }
        }
        [0., 0., 0.001]
    }

    /// Fall through to coarser clipmaps for missing or positively saturated pages.
    fn sample_global_distance_field(&self, point: [f64; 3], limit: f32, first: usize) -> f32 {
        for (index, volume) in self.volumes.iter().enumerate().skip(first) {
            let sample = self.sample_clipmap(index as u32, volume.uv(point));
            if sample < 1. {
                let influence = FGlobalDistanceFieldLayout::INFLUENCE * 2. * volume.extent
                    / self.layout.resolution as f32;
                return (sample * 2. - 1.) * influence;
            }
        }
        limit
    }

    /// Integrate cone visibility along a normal inside one common clipmap footprint.
    pub fn approximate_ao(
        &self,
        point: [f64; 3],
        normal: [f32; 3],
        params: FDistanceFieldAOParameters,
    ) -> Result<f32, String> {
        let Some(first) = self
            .volumes
            .iter()
            .position(|v| v.interior(point) > params.max_distance)
        else {
            return Ok(1.);
        };
        if params.num_steps == 0 {
            return Err("No distance field occlusion steps".into());
        }
        let mut distance = params.step_distance;
        let mut weight = 0.5;
        let mut total = 0.;
        let mut visibility = 0.;
        for step in 0..params.num_steps {
            let t = distance + params.distance_bias;
            if !t.is_finite() || t <= 0. {
                return Err(format!(
                    "Invalid distance {t} at ambient occlusion step {step}"
                ));
            }
            let sample = std::array::from_fn(|i| point[i] + f64::from(normal[i] * t));
            let nearest = self.sample_global_distance_field(sample, t, first).max(0.);
            visibility += weight * nearest / t;
            total += weight;
            weight *= 0.5;
            distance *= params.step_scale;
        }
        Ok((visibility / total).clamp(0., 1.))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub struct FGlobalSDFClipmapIndex(u32);

impl FGlobalSDFClipmapIndex {
    /// Return the packed shader index of the hit volume.
    pub fn index(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FGlobalSDFTraceInput {
    pub origin: [f64; 3],
    pub direction: [f32; 3],
    pub min_trace_distance: f32,
    pub max_trace_distance: f32,
    pub step_factor: f32,
    pub min_step_factor: f32,
    pub expand_surface_using_ray_time: bool,
    pub initial_max_distance: f32,
    pub voxel_size_relative_bias: f32,
    pub voxel_size_relative_ray_end_bias: f32,
    pub dither_screen_coord: Option<[f32; 2]>,
}

impl FGlobalSDFTraceInput {
    /// Set up the default near-field query with no additional origin or end bias.
    pub fn new(
        origin: [f64; 3],
        direction: [f32; 3],
        range: std::ops::Range<f32>,
        step_factor: f32,
        min_step_factor: f32,
    ) -> Self {
        Self {
            origin,
            direction,
            min_trace_distance: range.start,
            max_trace_distance: range.end,
            step_factor,
            min_step_factor,
            expand_surface_using_ray_time: true,
            initial_max_distance: 0.,
            voxel_size_relative_bias: 0.,
            voxel_size_relative_ray_end_bias: 0.,
            dither_screen_coord: None,
        }
    }

    /// Retain the high precision world-space origin through evaluation.
    pub fn position(&self, t: f32) -> [f64; 3] {
        std::array::from_fn(|i| self.origin[i] + f64::from(self.direction[i] * t))
    }

    /// Evaluate interleaved noise for one frame or one of its 256 substeps.
    fn noise([u, v]: [f32; 2], frame: u32) -> f32 {
        let x = u + frame as f32 * (47. * 0.695);
        let y = v + frame as f32 * (17. * 0.695);
        let h = x * 0.06711056 + y * 0.00583715;
        (52.982_918 * (h - h.floor())).fract()
    }

    /// Accept a partially covered step only when both dither thresholds pass.
    fn accept(&self, settings: &FGlobalSDFTraceSettings, coverage: f32, step: u32) -> bool {
        let Some(pixel) = self.dither_screen_coord else {
            return true;
        };
        let frame = settings.frame_index & 7;
        let transparent = 1. - coverage;
        Self::noise(pixel, frame * 256 + step) * transparent <= settings.step_threshold
            && Self::noise(pixel, frame) * transparent <= settings.trace_threshold
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FGlobalSDFTraceSettings {
    pub frame_index: u32,
    pub covered_expand: f32,
    pub not_covered_expand: f32,
    pub not_covered_min_step: f32,
    pub step_threshold: f32,
    pub trace_threshold: f32,
    pub simple_coverage: bool,
    pub use_coverage: bool,
}

impl FGlobalSDFTraceSettings {
    /// Bind the view's coverage permutation and per-frame transparency controls.
    pub fn new(settings: FLumenSceneViewSettings, frame_index: u32, use_coverage: bool) -> Self {
        let options = settings.global_distance_field;
        let [
            covered_expand,
            not_covered_expand,
            not_covered_min_step,
            step_threshold,
            trace_threshold,
        ] = options.trace_parameters();
        Self {
            frame_index,
            covered_expand,
            not_covered_expand,
            not_covered_min_step,
            step_threshold,
            trace_threshold,
            simple_coverage: options.simple_coverage,
            use_coverage,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FGlobalSDFTraceHit {
    pub time: f32,
    pub clipmap: FGlobalSDFClipmapIndex,
    pub expand_surface_amount: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FGlobalSDFTraceResult {
    pub hit: Option<FGlobalSDFTraceHit>,
    pub total_steps_taken: u32,
}

impl FGlobalDistanceFieldMip {
    /// Intersect a finite segment against the interior after excluding the half-voxel border.
    fn intersection(&self, ray: &FGlobalSDFTraceInput, length: f32, half: f32) -> [f32; 2] {
        let extent = self.extent - half;
        let mut start = 0f32;
        let mut end = 1f32;
        for axis in 0..3 {
            let center = (self.center[axis] - ray.origin[axis]) as f32;
            let delta = ray.direction[axis] * length;
            if delta == 0. {
                if center.abs() > extent {
                    return [1., 0.];
                }
                continue;
            }
            let inv = delta.recip();
            let a = (center - extent) * inv;
            let b = (center + extent) * inv;
            start = start.max(a.min(b));
            end = end.min(a.max(b));
        }
        [start.min(1.), end.max(0.)]
    }

    /// Sample a clamped coarse volume without filtering into its neighboring clipmap.
    fn coarse(&self, point: [f64; 3], side: u32) -> f32 {
        let coords = std::array::from_fn(|axis| {
            let local = (point[axis] - self.center[axis]) as f32;
            let uv = local * self.transform[3] + 0.5;
            (uv * side as f32 - 0.5).clamp(0., (side - 1) as f32)
        });
        FGlobalDistanceFieldPageData::trilinear(&self.values, side as usize, coords)
    }
}

impl FGlobalDistanceFieldAtlas {
    /// Clip the remaining ray against the outermost volume before distant tracing.
    pub fn clip_ray_to_start_outside(&self, ray: &mut FGlobalSDFTraceInput) {
        let Some(last) = self.volumes.last() else {
            return;
        };
        let length = ray.max_trace_distance;
        let half = last.extent / self.layout.resolution as f32;
        let [a, b] = last.intersection(ray, length, half);
        if a < b {
            let fraction = ((32. / 31.) * b - 1. / 31.).max(0.);
            for (origin, direction) in ray.origin.iter_mut().zip(ray.direction) {
                *origin += f64::from(direction * fraction * length);
            }
            ray.max_trace_distance = (length * (1. - fraction)).max(0.);
        }
    }

    /// Select the fine distance and coverage only inside the coarse transition band.
    fn trace_sample(
        &self,
        level: u32,
        point: [f64; 3],
        influence: f32,
        settings: &FGlobalSDFTraceSettings,
    ) -> [f32; 2] {
        let volume = &self.volumes[level as usize];
        let coarse = volume.coarse(point, self.layout.mip_resolution);
        let uv = volume.uv(point);
        if coarse < self.layout.mip_transition()
            && let Some(page) = self.page(level, uv)
            && let Some(data) = page.id().and_then(|id| self.data.get(&id))
        {
            let local = uv.map(|x| (x * self.layout.table[0] as f32).fract());
            let coverage = if !settings.use_coverage || !page.has_coverage() {
                1.
            } else if settings.simple_coverage {
                0.
            } else {
                FGlobalDistanceFieldPageData::trilinear(&data.coverage, 4, local.map(|v| v * 3.))
            };
            return [(2. * data.sample(local) - 1.) * influence, coverage];
        }
        [
            (2. * coarse - 1.) * (self.layout.mip_factor as f32 * influence),
            1.,
        ]
    }

    /// March outward through the clipmaps with continuous ray times and coverage-dependent steps.
    pub fn ray_trace_global_distance_field(
        &self,
        ray: &FGlobalSDFTraceInput,
        settings: &FGlobalSDFTraceSettings,
    ) -> FGlobalSDFTraceResult {
        let mut result = FGlobalSDFTraceResult::default();
        let start = ray.position(ray.min_trace_distance);
        let texel = 1. / self.layout.resolution as f32;
        let first = self
            .volumes
            .iter()
            .position(|v| v.interior(start) > v.extent * texel)
            .unwrap_or(0);
        let mut max_distance = ray.initial_max_distance;
        let mut previous_exit = ray.min_trace_distance;
        for (index, volume) in self.volumes.iter().enumerate().skip(first) {
            let half = volume.extent * texel;
            let bias = half * ray.voxel_size_relative_bias;
            let length = ray.max_trace_distance - half * ray.voxel_size_relative_ray_end_bias;
            let [entry, exit] = volume.intersection(ray, length, half);
            let mut time = (entry * length).max(previous_exit).max(bias);
            let exit = exit * length;
            if time >= exit {
                continue;
            }
            previous_exit = exit;
            let influence = FGlobalDistanceFieldLayout::INFLUENCE * 2. * half;
            let mut step = 0;
            while step < 256 {
                let [distance, coverage] =
                    self.trace_sample(index as u32, ray.position(time), influence, settings);
                max_distance = distance.max(max_distance);
                let expand_time = if ray.expand_surface_using_ray_time {
                    time - bias
                } else {
                    max_distance
                };
                let scale = settings.not_covered_expand
                    + coverage * (settings.covered_expand - settings.not_covered_expand);
                let expand = half * (expand_time / (2. * half)).clamp(0., 1.) * scale;
                if distance < expand && ray.accept(settings, coverage, step) {
                    result.hit = Some(FGlobalSDFTraceHit {
                        time: (time + distance - expand).max(0.),
                        clipmap: FGlobalSDFClipmapIndex(index as u32),
                        expand_surface_amount: expand,
                    });
                    break;
                }
                let factor =
                    settings.not_covered_min_step + coverage * (1. - settings.not_covered_min_step);
                let min_step = ray.min_step_factor * half * factor;
                time += (distance * ray.step_factor).max(min_step);
                if time > exit {
                    break;
                }
                step += 1;
            }
            result.total_steps_taken += step;
            if result.hit.is_some() {
                break;
            }
        }
        result
    }
}

use crate::distance_field_object_management::FGPUSceneInstanceIndex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct FObjectGridCell([u32; 4]);

impl Default for FObjectGridCell {
    /// Reserve the all-ones sentinel for empty positions.
    fn default() -> Self {
        Self([u32::MAX; 4])
    }
}

impl FObjectGridCell {
    /// Interleave two bits of each local coordinate to address the four cubed object grid.
    fn morton([x, y, z]: [u32; 3]) -> usize {
        let spread = |v: u32| (v & 1) | ((v & 2) << 2);
        (spread(x) | (spread(y) << 1) | (spread(z) << 2)) as usize
    }

    /// Prefer shorter quantized distances and then the lower instance ID.
    fn insert(&mut self, id: FGPUSceneInstanceIndex, distance: f32, extent: f32, limit: f32) {
        if distance.abs() >= limit {
            return;
        }
        let bias = 0.25 * extent;
        let normalized = ((distance + bias) / (limit + bias)).clamp(0., 1.);
        let key = ((normalized * 256.).min(255.) as u32) << 24 | (id.0 & 0x00ff_ffff);
        let max = self.0.into_iter().fold(0, u32::max);
        if key < max
            && let Some(slot) = self.0.iter_mut().find(|n| **n == max)
        {
            *slot = key
        }
    }

    /// Sort in the same adjacent compare order as the object-grid dispatch.
    fn order(&mut self) {
        for end in (1..4).rev() {
            for i in 0..end {
                if self.0[i] > self.0[i + 1] {
                    self.0.swap(i, i + 1)
                }
            }
        }
    }

    /// Decode scene addresses until the first unused slot.
    pub fn instances(&self) -> impl Iterator<Item = FGPUSceneInstanceIndex> + '_ {
        self.0
            .iter()
            .copied()
            .take_while(|v| *v != u32::MAX)
            .map(|v| FGPUSceneInstanceIndex(v & 0x00ff_ffff))
    }
}

impl FGlobalDistanceFieldPass<'_> {
    /// Merge the static candidates into the dynamic page before selecting four card owners.
    fn build_object_grid(
        &self,
        block: &mut FGlobalDistanceFieldPageData,
        base: [u32; 3],
        objects: &[FCulledDistanceFieldObject<'_>],
        parent: Option<&FGlobalDistanceFieldPageData>,
    ) -> Result<(), String> {
        let step = self.clip.voxel_size;
        let half = 0.5 * step;
        let extent = half * 7. / 4.;
        let band = 3. * half;
        let limit = 1.44 * extent + band;
        let tile_extent = half * 7.;
        let tile_limit = 1.44 * tile_extent + band;
        let bias = half - self.clip.extent;
        let center = base.map(|v| (v as f32 + 3.5) * step + bias);
        if let Some(parent) = parent {
            block.grid = parent.grid
        }
        for object in objects {
            if object.distance_squared(center, tile_extent) >= tile_limit * tile_limit {
                continue;
            }
            let id = FGPUSceneInstanceIndex(object.object.data[5][3].to_bits());
            for lane in 0..64 {
                let local = [lane & 3, (lane >> 2) & 3, lane >> 4];
                let cell = std::array::from_fn(|i| (base[i] + 2 * local[i]) as f32 * step + bias);
                if object.distance_squared(cell, extent) > band * band {
                    continue;
                }
                let world = self.position(cell);
                let distance = self
                    .fields
                    .distance_to_nearest_surface_for_object(object.object, world, limit)
                    .map_err(|e| format!("Find card owner {id:?} at {world:?}: {e}"))?;
                block.grid[FObjectGridCell::morton(local)].insert(id, distance, extent, limit);
            }
        }
        for cell in &mut block.grid {
            cell.order()
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FGlobalSDFCardSample {
    pub position: [f64; 3],
    pub normal: [f32; 3],
    pub radius: f32,
    pub depth_bias: f32,
    pub radiance_factor: f32,
    pub cell: FObjectGridCell,
}

impl FGlobalDistanceFieldAtlas {
    /// Locate a cell in the wrapped page without crossing a clipmap boundary.
    pub fn object_grid_cell(
        &self,
        index: FGlobalSDFClipmapIndex,
        point: [f64; 3],
    ) -> Option<FObjectGridCell> {
        let volume = self.volumes.get(index.0 as usize)?;
        let uv = volume.uv(point);
        let id = self.page(index.0, uv)?.id()?;
        let cell = uv.map(|v| ((v * self.layout.table[0] as f32).fract().fract() * 4.) as u32);
        Some(self.data.get(&id)?.grid[FObjectGridCell::morton(cell)])
    }

    /// Resolve surface cache owners at a normal-offset location while sampling the original hit point.
    pub fn evaluate_global_distance_field_hit(
        &self,
        ray: &FGlobalSDFTraceInput,
        hit: FGlobalSDFTraceHit,
        start_radius: f32,
        tan_cone_angle: f32,
        zero_inside: bool,
    ) -> Option<FGlobalSDFCardSample> {
        let index = hit.clipmap;
        let volume = self.volumes.get(index.0 as usize)?;
        let position = ray.position(hit.time);
        let normal = self.surface_normal(position, index.0, ray.direction.map(|d| -d));
        let half = volume.extent / self.layout.resolution as f32;
        let offset = std::array::from_fn(|i| position[i] + f64::from(normal[i] * half));
        let factor = if zero_inside && hit.time <= ray.min_trace_distance {
            0.
        } else if ray.expand_surface_using_ray_time {
            let t = ((hit.time - 1.5 * half) / (2. * half - 1.5 * half)).clamp(0., 1.);
            t * t * (3. - 2. * t)
        } else {
            1.
        };
        let cell = if factor > 0. {
            self.object_grid_cell(index, offset).unwrap_or_default()
        } else {
            FObjectGridCell::default()
        };
        Some(FGlobalSDFCardSample {
            position,
            normal,
            radius: start_radius + tan_cone_angle * hit.time,
            depth_bias: 3. * half,
            radiance_factor: factor,
            cell,
        })
    }
}
