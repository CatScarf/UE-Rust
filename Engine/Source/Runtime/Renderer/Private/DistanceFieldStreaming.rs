use render_assets::distance_field_volume_data::{
    self as df, FDistanceFieldVolumeData, FSparseDistanceFieldMipView,
};
use std::ops::Range;
use std::sync::Arc;
use ue_engine::span_allocator::FSpanAllocator;

const MAX_STREAMING_REQUESTS: usize = 4095;

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FDistanceFieldAssetId(u64);

impl FDistanceFieldAssetId {
    /// Return the shader-visible index without the CPU generation.
    pub fn index(self) -> u32 {
        self.0 as u32
    }
}

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FDistanceFieldBlock(u32);

#[derive(Default)]
pub struct FDistanceFieldBlockAllocator {
    free: Vec<FDistanceFieldBlock>,
    high_water: u32,
}

impl FDistanceFieldBlockAllocator {
    /// Reuse blocks in reverse release order before extending the texture.
    fn allocate(
        &mut self,
        count: u32,
        block_size: u32,
    ) -> Result<Vec<FDistanceFieldBlock>, String> {
        let reused = self.free.len().min(count as usize);
        let additional = count - reused as u32;
        let end = self
            .high_water
            .checked_add(additional)
            .ok_or("Brick block count overflow")?;
        end.checked_mul(block_size)
            .ok_or("Brick atlas index overflow")?;
        let mut blocks = Vec::with_capacity(count as usize);
        blocks.extend(self.free.drain(self.free.len() - reused..).rev());
        blocks.extend((self.high_water..end).map(FDistanceFieldBlock));
        self.high_water = end;
        Ok(blocks)
    }

    /// Keep high-water allocation stable across eviction and replacement.
    fn free(&mut self, mut blocks: Vec<FDistanceFieldBlock>) {
        self.free.append(&mut blocks)
    }

    /// Count physical blocks including the unused suffix of each final block.
    fn allocated(&self) -> u32 {
        self.high_water - self.free.len() as u32
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FDistanceFieldAtlasSettings {
    pub brick_atlas_size_xy: u32,
    pub max_size_z: u32,
    pub block_size_in_bricks: u32,
    pub upload_limit_kbytes: u32,
    pub reverse_allocation_order: bool,
}

impl Default for FDistanceFieldAtlasSettings {
    /// Select the standard linear indirection table and mesh streaming budgets.
    fn default() -> Self {
        Self {
            brick_atlas_size_xy: 128,
            max_size_z: 32,
            block_size_in_bricks: 16,
            upload_limit_kbytes: 8192,
            reverse_allocation_order: false,
        }
    }
}

impl FDistanceFieldAtlasSettings {
    /// Require power-of-two slices for the linear brick address shader permutation.
    fn validate(self) -> Result<(), String> {
        if !self.brick_atlas_size_xy.is_power_of_two()
            || self.brick_atlas_size_xy >= df::MAX_INDIRECTION_DIMENSION
            || self.max_size_z >= df::MAX_INDIRECTION_DIMENSION
            || self.block_size_in_bricks == 0
        {
            return Err(format!(
                "Invalid mesh distance field atlas configuration {self:?}"
            ));
        }
        Ok(())
    }

    /// Leave one slice of headroom for the next frame of coarse allocations.
    fn streaming_limit(self) -> u32 {
        self.max_size_z.saturating_sub(1) * self.brick_atlas_size_xy.pow(2)
    }

    /// Grow in powers of two up to the target, then use groups of four slices.
    fn dimensions(self, bricks: u32) -> [u32; 3] {
        let xy = self.brick_atlas_size_xy;
        let z = bricks.div_ceil(xy * xy);
        let depth = if z <= self.max_size_z {
            z.next_power_of_two()
        } else {
            z.div_ceil(4) * 4
        };
        [xy, xy, depth]
    }

    /// Translate a global brick index to the base texel block of the scatter upload.
    fn coordinate(self, index: u32) -> [u32; 4] {
        let size = self.brick_atlas_size_xy;
        [index % size, index / size % size, index / (size * size), 0]
    }
}

struct FDistanceFieldAssetMipState {
    span: Range<usize>,
    blocks: Vec<FDistanceFieldBlock>,
}

impl FDistanceFieldAssetMipState {
    /// Relocate an asset-local brick while preserving its intra-block offset.
    fn relocate(&self, index: u32, block_size: u32) -> u32 {
        if index == df::INVALID_BRICK_INDEX {
            return index;
        }
        let block = self.blocks[(index / block_size) as usize];
        block.0 * block_size + index % block_size
    }
}

struct FDistanceFieldAssetState {
    id: FDistanceFieldAssetId,
    built_data: Arc<FDistanceFieldVolumeData>,
    references: u32,
    wanted: u8,
    reversed_mips: Vec<FDistanceFieldAssetMipState>,
}

impl FDistanceFieldAssetState {
    /// Convert the resident-first shader order to the build's finest-first array.
    fn source(&self, reversed: usize) -> Result<FSparseDistanceFieldMipView<'_>, String> {
        let level = (df::NUM_MIPS - 1)
            .checked_sub(reversed)
            .ok_or("Invalid reversed mip index")?;
        self.built_data
            .mip(level)
            .ok_or_else(|| format!("Missing source level {level} for {:?}", self.id))
    }

    /// Pack one native three-row shader record without floating-point conversion of the header.
    fn shader_record(&self, reversed: usize) -> [[u32; 4]; 3] {
        let Some(state) = self.reversed_mips.get(reversed) else {
            return [[0; 4]; 3];
        };
        let source = &self.built_data.mips()[df::NUM_MIPS - 1 - reversed];
        let [x, y, z] = source.indirection_dimensions;
        let dimensions = x | (y << 10) | (z << 20) | ((self.reversed_mips.len() as u32) << 30);
        let [scale, bias] = source.distance_field_to_volume_scale_bias;
        let row = |v: [f32; 3], w: f32| {
            [
                (v[0] * x as f32).to_bits(),
                (v[1] * y as f32).to_bits(),
                (v[2] * z as f32).to_bits(),
                w.to_bits(),
            ]
        };
        [
            [dimensions, state.span.start as u32, 0, 0],
            row(source.volume_to_virtual_uv_scale, scale),
            row(source.volume_to_virtual_uv_add, bias),
        ]
    }
}

#[derive(Clone, Copy)]
struct FDistanceFieldReadRequest {
    id: FDistanceFieldAssetId,
    reversed: usize,
    bricks: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct FDistanceFieldStreamingRequest {
    pub asset: FDistanceFieldAssetId,
    pub wanted_mips: u8,
}

#[derive(Debug, Default)]
pub struct FDistanceFieldAtlasUpload {
    pub dimensions: [u32; 3],
    pub indirection_entries: usize,
    pub indirection: Vec<(u32, Vec<u32>)>,
    pub brick_coordinates: Vec<[u32; 4]>,
    pub brick_data: Vec<[u8; df::BRICK_BYTES]>,
    pub assets: Vec<(u32, [[u32; 4]; 3])>,
}

impl FDistanceFieldAtlasUpload {
    /// Emit contiguous normalized G8 blocks and their scatter coordinates in the same order.
    fn append(
        &mut self,
        settings: FDistanceFieldAtlasSettings,
        state: &FDistanceFieldAssetMipState,
        source: FSparseDistanceFieldMipView<'_>,
    ) {
        let global = |i| state.relocate(i, settings.block_size_in_bricks);
        let entries = source.indirection().map(global).collect();
        self.indirection.push((state.span.start as u32, entries));
        self.brick_coordinates.extend(
            (0..source.descriptor().num_distance_field_bricks)
                .map(|i| settings.coordinate(global(i))),
        );
        self.brick_data.extend_from_slice(source.bricks());
    }
}

pub struct FDistanceFieldSceneExtension {
    settings: FDistanceFieldAtlasSettings,
    table: FSpanAllocator,
    blocks: FDistanceFieldBlockAllocator,
    assets: Vec<Option<FDistanceFieldAssetState>>,
    vacancies: Vec<u32>,
    generation: u32,
    pending: Vec<FDistanceFieldAssetId>,
    removed: Vec<u32>,
    reads: Vec<FDistanceFieldReadRequest>,
}

impl FDistanceFieldSceneExtension {
    /// Report outstanding bulk transfers while a clipmap awaits its finer mips.
    pub fn has_pending_streaming(&self) -> bool {
        !self.reads.is_empty() || !self.pending.is_empty()
    }

    /// Initialize an empty scene without reserving the full physical atlas.
    pub fn new(settings: FDistanceFieldAtlasSettings) -> Result<Self, String> {
        settings
            .validate()
            .map_err(|e| format!("Initialize distance field scene: {e}"))?;
        Ok(Self {
            settings,
            table: FSpanAllocator::new(false),
            blocks: Default::default(),
            assets: Vec::new(),
            vacancies: Vec::new(),
            generation: 0,
            pending: Vec::new(),
            removed: Vec::new(),
            reads: Vec::new(),
        })
    }

    /// Test both the sparse slot and generation before consuming asynchronous work.
    fn asset(&self, id: FDistanceFieldAssetId) -> Option<&FDistanceFieldAssetState> {
        self.assets
            .get(id.index() as usize)?
            .as_ref()
            .filter(|a| a.id == id)
    }

    /// Expose the committed mip count independently of outstanding reads.
    pub fn resident_mips(&self, id: FDistanceFieldAssetId) -> Option<usize> {
        self.asset(id).map(|a| a.reversed_mips.len())
    }

    /// Register shared mesh data once and retain it until the last instance goes away.
    pub fn add(
        &mut self,
        volume: Arc<FDistanceFieldVolumeData>,
    ) -> Result<FDistanceFieldAssetId, String> {
        if let Some(asset) = self
            .assets
            .iter_mut()
            .flatten()
            .find(|a| Arc::ptr_eq(&a.built_data, &volume))
        {
            asset.references = asset
                .references
                .checked_add(1)
                .ok_or("Distance field reference overflow")?;
            return Ok(asset.id);
        }
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or("Distance field generation overflow")?;
        let slot = if let Some(index) = self.vacancies.pop() {
            index
        } else {
            let index = u32::try_from(self.assets.len())
                .map_err(|e| format!("Allocate distance field asset: {e}"))?;
            if index > u32::MAX / df::NUM_MIPS as u32 - 1 {
                return Err("Distance field shader slot overflow".into());
            }
            self.assets.push(None);
            index
        };
        let id = FDistanceFieldAssetId((u64::from(self.generation) << 32) | u64::from(slot));
        self.assets[slot as usize] = Some(FDistanceFieldAssetState {
            id,
            built_data: volume,
            references: 1,
            wanted: 1,
            reversed_mips: Vec::with_capacity(df::NUM_MIPS),
        });
        self.pending.push(id);
        Ok(id)
    }

    /// Resolve the mesh only when a distance field consumer registers its instance.
    pub fn add_instance(
        &mut self,
        mesh: &ue_engine::mesh::FStaticMeshInstance,
        instance: usize,
    ) -> Result<Option<FDistanceFieldAssetId>, String> {
        let volume = mesh
            .distance_field_volume(instance)
            .map_err(|e| format!("Read mesh field instance {instance}: {e}"))?;
        volume
            .map(|field| self.add(Arc::clone(field)))
            .transpose()
            .map_err(|e| format!("Register mesh field instance {instance}: {e}"))
    }

    /// Release a mip's table interval and recycle the original block list as one range.
    fn free_mip(&mut self, mip: FDistanceFieldAssetMipState) -> Result<(), String> {
        self.table
            .free(mip.span)
            .map_err(|e| format!("Retire distance field indirection entries: {e}"))?;
        self.blocks.free(mip.blocks);
        Ok(())
    }

    /// Purge pending additions and mark the shader slot for clearing on final release.
    pub fn remove(&mut self, id: FDistanceFieldAssetId) -> Result<(), String> {
        let slot = self
            .assets
            .get_mut(id.index() as usize)
            .ok_or_else(|| format!("Unknown field {id:?}"))?;
        let asset = slot
            .as_mut()
            .filter(|a| a.id == id)
            .ok_or_else(|| format!("Stale field {id:?}"))?;
        if asset.references > 1 {
            asset.references -= 1;
            return Ok(());
        }
        let state = slot.take().ok_or("Missing released distance field")?;
        for mip in state.reversed_mips {
            self.free_mip(mip)
                .map_err(|e| format!("Remove {id:?}: {e}"))?;
        }
        self.pending.retain(|&key| key != id);
        self.removed.push(id.index());
        self.vacancies.push(id.index());
        Ok(())
    }

    /// Preserve generation tags when the readback ring is issued.
    pub fn asset_snapshot(&self) -> Vec<Option<FDistanceFieldAssetId>> {
        self.assets
            .iter()
            .map(|v| v.as_ref().map(|a| a.id))
            .collect()
    }

    /// Decode a capped GPU request list against the corresponding submission snapshot.
    pub fn decode_requests(
        snapshot: &[Option<FDistanceFieldAssetId>],
        words: &[u32],
    ) -> Result<Vec<FDistanceFieldStreamingRequest>, String> {
        let (&count, tail) = words
            .split_first()
            .ok_or("Missing distance field request counter")?;
        let count = (count as usize).min(MAX_STREAMING_REQUESTS);
        let entries = tail
            .get(..count * 2)
            .ok_or_else(|| format!("Truncated field request list for {count} assets"))?;
        let mut requests = Vec::with_capacity(count);
        for &[index, wanted] in entries.as_chunks::<2>().0 {
            let Some(&Some(asset)) = snapshot.get(index as usize) else {
                continue;
            };
            if !(1..=df::NUM_MIPS as u32).contains(&wanted) {
                return Err(format!("Invalid mip count {wanted} for {asset:?}"));
            }
            requests.push(FDistanceFieldStreamingRequest {
                asset,
                wanted_mips: wanted as u8,
            });
        }
        Ok(requests)
    }

    /// Admit intermediate levels globally before requesting any finest levels.
    fn process_streaming_requests(
        &mut self,
        requests: &[FDistanceFieldStreamingRequest],
        changed: &mut Vec<(FDistanceFieldAssetId, usize)>,
    ) -> Result<Vec<FDistanceFieldReadRequest>, String> {
        let mut reserved =
            u64::from(self.blocks.allocated()) * u64::from(self.settings.block_size_in_bricks);
        reserved += self.reads.iter().map(|r| u64::from(r.bricks)).sum::<u64>();
        let mut next = Vec::new();
        let mut active: std::collections::HashSet<_> = self.reads.iter().map(|r| r.id).collect();
        for fine in [false, true] {
            for request in requests.iter().take(MAX_STREAMING_REQUESTS) {
                let id = request.asset;
                let Some(asset) = self
                    .assets
                    .get_mut(id.index() as usize)
                    .and_then(Option::as_mut)
                    .filter(|a| a.id == id)
                else {
                    continue;
                };
                asset.wanted = request.wanted_mips;
                let wanted = usize::from(asset.wanted);
                let resident = asset.reversed_mips.len();
                if !fine && wanted < resident {
                    let dropped = asset
                        .reversed_mips
                        .pop()
                        .ok_or("No distance field mip to evict")?;
                    self.free_mip(dropped)
                        .map_err(|e| format!("Evict {id:?}: {e}"))?;
                    changed.push((id, 0));
                } else if resident > 0
                    && wanted > resident
                    && fine == (resident == df::NUM_MIPS - 1)
                    && reserved <= u64::from(self.settings.streaming_limit())
                    && active.insert(id)
                {
                    let mip = asset
                        .source(resident)
                        .map_err(|e| format!("Request {id:?} mip {resident}: {e}"))?;
                    let bricks = mip.descriptor().num_distance_field_bricks;
                    next.push(FDistanceFieldReadRequest {
                        id,
                        reversed: resident,
                        bricks,
                    });
                    reserved += u64::from(bricks);
                }
            }
        }
        Ok(next)
    }

    /// Consume completed editor bulk reads in swap-removal order, charging full uploads.
    fn process_read_requests(&mut self) -> Vec<FDistanceFieldReadRequest> {
        let mut ready = Vec::new();
        let mut bytes = 0u64;
        for id in std::mem::take(&mut self.pending) {
            if let Some(asset) = self.asset(id) {
                let bricks = asset.built_data.mips()[df::NUM_MIPS - 1].num_distance_field_bricks;
                bytes += u64::from(bricks) * df::BRICK_BYTES as u64;
                ready.push(FDistanceFieldReadRequest {
                    id,
                    reversed: 0,
                    bricks,
                });
            }
        }
        while !self.reads.is_empty() {
            let request = self.reads.swap_remove(0);
            if self.resident_mips(request.id) == Some(request.reversed) {
                bytes += u64::from(request.bricks) * df::BRICK_BYTES as u64;
                ready.push(request);
            }
            if bytes >= u64::from(self.settings.upload_limit_kbytes) * 1024 {
                break;
            }
        }
        ready
    }

    /// Reserve a contiguous table and scatter the asset's bricks across independent blocks.
    fn allocate_mip(&mut self, request: FDistanceFieldReadRequest) -> Result<(), String> {
        let id = request.id;
        let asset = self
            .assets
            .get_mut(id.index() as usize)
            .and_then(Option::as_mut)
            .filter(|a| a.id == id)
            .ok_or_else(|| format!("Unknown upload asset {id:?}"))?;
        if request.reversed != asset.reversed_mips.len() {
            return Err(format!("Out-of-order mip {} for {id:?}", request.reversed));
        }
        let source = asset
            .source(request.reversed)
            .map_err(|e| format!("Bind upload source: {e}"))?;
        let entries = source
            .descriptor()
            .table_entries()
            .map_err(|e| format!("Allocate sparse entries: {e}"))?;
        let block_size = self.settings.block_size_in_bricks;
        let blocks = self
            .blocks
            .allocate(request.bricks.div_ceil(block_size), block_size)
            .map_err(|e| format!("Reserve field bricks: {e}"))?;
        let span = match self.table.allocate(entries) {
            Ok(span) => span,
            Err(e) => {
                self.blocks.free(blocks);
                return Err(format!("Allocate field table: {e}"));
            }
        };
        if span.end > u32::MAX as usize {
            self.blocks.free(blocks);
            self.table
                .free(span)
                .map_err(|e| format!("Roll back field span: {e}"))?;
            return Err("Distance field table exceeds 32-bit shader offsets".into());
        }
        asset
            .reversed_mips
            .push(FDistanceFieldAssetMipState { span, blocks });
        Ok(())
    }

    /// Advance editor-resident bulk reads and produce linear-indirection scatter uploads.
    pub fn update_distance_field_atlas(
        &mut self,
        requests: &[FDistanceFieldStreamingRequest],
    ) -> Result<FDistanceFieldAtlasUpload, String> {
        if requests
            .iter()
            .take(MAX_STREAMING_REQUESTS)
            .any(|r| !(1..=df::NUM_MIPS as u8).contains(&r.wanted_mips))
        {
            return Err("Invalid requested mesh distance field mip count".into());
        }
        let mut changed = Vec::new();
        let next = self
            .process_streaming_requests(requests, &mut changed)
            .map_err(|e| format!("Schedule field residency: {e}"))?;
        self.table.consolidate();
        let ready = self.process_read_requests();
        for offset in 0..ready.len() {
            let i = if self.settings.reverse_allocation_order {
                ready.len() - offset - 1
            } else {
                offset
            };
            self.allocate_mip(ready[i]).map_err(|e| {
                format!("Allocate {:?} mip {}: {e}", ready[i].id, ready[i].reversed)
            })?;
        }
        let mut upload = FDistanceFieldAtlasUpload {
            dimensions: self
                .settings
                .dimensions(self.blocks.high_water * self.settings.block_size_in_bricks),
            indirection_entries: self.table.max_size().max(4).next_power_of_two(),
            ..Default::default()
        };
        for slot in self.removed.drain(..) {
            if self.assets[slot as usize].is_none() {
                upload
                    .assets
                    .push((slot * df::NUM_MIPS as u32, [[0; 4]; 3]))
            }
        }
        for request in &ready {
            let asset = self
                .asset(request.id)
                .ok_or("Missing mesh field after allocation")?;
            let state = &asset.reversed_mips[request.reversed];
            let source = asset
                .source(request.reversed)
                .map_err(|e| format!("Upload {:?}: {e}", request.id))?;
            upload.append(self.settings, state, source);
            if request.reversed > 0 {
                changed.push((request.id, 0))
            }
        }
        changed.extend(ready.iter().map(|r| (r.id, r.reversed)));
        for (id, level) in changed {
            let asset = self
                .asset(id)
                .ok_or("Missing distance field shader descriptor")?;
            let target = id.index() * df::NUM_MIPS as u32 + level as u32;
            upload.assets.push((target, asset.shader_record(level)));
        }
        self.reads.extend(next);
        Ok(upload)
    }

    /// Sample the actual resident mip prefix in shader order for CPU scene queries.
    pub fn distance_to_mesh_surface(
        &self,
        id: FDistanceFieldAssetId,
        point: [f32; 3],
    ) -> Result<f32, String> {
        let asset = self
            .asset(id)
            .ok_or_else(|| format!("Unknown distance field {id:?}"))?;
        let mut result = None;
        for level in 0..asset.reversed_mips.len() {
            let view = asset
                .source(level)
                .map_err(|e| format!("Fetch resident field {id:?}: {e}"))?;
            let sample = view.sample(point);
            result = Some(sample);
            if sample.abs() > 0.25 * view.descriptor().max_distance() {
                break;
            }
        }
        result.ok_or_else(|| format!("Asset {id:?} has no uploaded mesh field"))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FDistanceFieldStreamingView {
    pub origin: [f64; 3],
    pub outer_extent: f32,
    pub inner_extent: f32,
    pub force_num_mips: u8,
}

impl FDistanceFieldStreamingView {
    /// Use the outer and halfway global distance field clipmaps for Lumen views.
    pub fn lumen(
        origin: [f64; 3],
        settings: ue_engine::scalability::FLumenSceneViewSettings,
    ) -> Self {
        let levels = settings.num_clipmaps as i32;
        Self {
            origin,
            outer_extent: crate::global_distance_field::clipmap_extent(settings, levels - 1),
            inner_extent: crate::global_distance_field::clipmap_extent(
                settings,
                (levels / 2 - 1).max(0),
            ),
            force_num_mips: 0,
        }
    }

    /// Test the object box against both clipmaps with inclusive face contacts.
    fn wanted(
        self,
        object: &crate::distance_field_object_management::FDistanceFieldObjectData,
    ) -> u8 {
        if self.force_num_mips != 0 {
            return self.force_num_mips.min(df::NUM_MIPS as u8);
        }
        let center = object.translated_center(self.origin);
        let distance = |extent: f32| -> f32 {
            center
                .iter()
                .zip(object.bounds[2])
                .map(|(c, b)| (c.abs() - (extent + b)).max(0.).powi(2))
                .sum()
        };
        if distance(self.outer_extent) > 0. {
            1
        } else if distance(self.inner_extent) > 0. {
            2
        } else {
            3
        }
    }
}

impl FDistanceFieldSceneExtension {
    /// Retain the generation check when accessing unstreamed bounds for an instance.
    pub(super) fn built_data(
        &self,
        id: FDistanceFieldAssetId,
    ) -> Option<&FDistanceFieldVolumeData> {
        self.asset(id).map(|v| v.built_data.as_ref())
    }

    /// Reduce per-view mip demand across all instances of each asset in shader index order.
    pub fn generate_streaming_requests(
        &self,
        views: &[FDistanceFieldStreamingView],
        objects: &[crate::distance_field_object_management::FDistanceFieldObjectData],
    ) -> Vec<FDistanceFieldStreamingRequest> {
        if objects.is_empty() || views.is_empty() {
            return Vec::new();
        }
        let mut wanted = vec![1u8; self.assets.len()];
        for view in views {
            for object in objects {
                if self.asset(object.asset).is_none() {
                    continue;
                }
                let entry = &mut wanted[object.asset.index() as usize];
                *entry = (*entry).max(view.wanted(object));
            }
        }
        self.assets
            .iter()
            .zip(wanted)
            .filter_map(|(state, wanted_mips)| {
                let asset = state.as_ref()?;
                let n = asset.reversed_mips.len();
                (n > 0 && n != usize::from(wanted_mips)).then_some(FDistanceFieldStreamingRequest {
                    asset: asset.id,
                    wanted_mips,
                })
            })
            .take(MAX_STREAMING_REQUESTS)
            .collect()
    }
}

#[derive(Default)]
pub struct FDistanceFieldStreamingReadbacks {
    pending: std::collections::VecDeque<(u64, Vec<Option<FDistanceFieldAssetId>>)>,
}

impl FDistanceFieldStreamingReadbacks {
    /// Preserve submission order without overwriting an outstanding transfer.
    pub fn enqueue(
        &mut self,
        scene: &FDistanceFieldSceneExtension,
        fence: u64,
    ) -> Result<bool, String> {
        if self.pending.len() >= 4 {
            return Ok(false);
        }
        if self.pending.back().is_some_and(|(prev, _)| *prev >= fence) {
            return Err(format!("Non-increasing field copy fence {fence}"));
        }
        self.pending.push_back((fence, scene.asset_snapshot()));
        Ok(true)
    }

    /// Consume only the newest completed request buffer, leaving later generations in flight.
    pub fn latest(
        &mut self,
        completed: u64,
        read: impl FnOnce(u64) -> Result<Vec<u32>, String>,
    ) -> Result<Option<Vec<FDistanceFieldStreamingRequest>>, String> {
        let ready = self
            .pending
            .iter()
            .take_while(|(fence, _)| *fence <= completed)
            .count();
        if ready == 0 {
            return Ok(None);
        }
        let (fence, snapshot) = &self.pending[ready - 1];
        let words =
            read(*fence).map_err(|e| format!("Map distance field feedback {fence}: {e}"))?;
        let decoded = FDistanceFieldSceneExtension::decode_requests(snapshot, &words)
            .map_err(|e| format!("Decode distance field feedback {fence}: {e}"))?;
        self.pending.drain(..ready);
        Ok(Some(decoded))
    }
}
