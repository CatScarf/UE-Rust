use crate::data_layer_manager::UDataLayerManager;
use crate::partition::UWorldPartition;
use crate::world_partition_runtime_hash::{
    EStreamingSourceTargetState, EWorldPartitionRuntimeCellState, FWorldPartitionStreamingSource,
    UWorldPartitionRuntimeCell,
};
use core_uobject::{package::FPackage, property::FPropertyTag, resource::FObjectExport};
use std::collections::BTreeMap;
use ue_core::archive::FArchive;

/// Runtime partition implementation flavor matching UE 6 RuntimePartition subclasses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ERuntimePartitionKind {
    LHGrid,
    Persistent,
}

/// Configured partition layer read from WorldPartitionRuntimeHashSet.RuntimePartitions.
#[derive(Clone, Debug)]
pub struct FRuntimePartitionDesc {
    pub name: String,
    pub kind: ERuntimePartitionKind,
    pub cell_size: u32,
    pub loading_range: f64,
    pub is_2d: bool,
    pub hlod_index: Option<i32>,
    pub client_only_visible: bool,
}

impl Default for FRuntimePartitionDesc {
    /// Construct UE 6 default LHGrid partition settings.
    fn default() -> Self {
        Self {
            name: "MainPartition".to_owned(),
            kind: ERuntimePartitionKind::LHGrid,
            cell_size: 12800,
            loading_range: 25600.,
            is_2d: true,
            hlod_index: None,
            client_only_visible: false,
        }
    }
}

/// Decision snapshot produced by querying WorldPartitionRuntimeHashSet against streaming sources.
#[derive(Clone, Debug, Default)]
pub struct FWorldPartitionStreamingUpdate {
    pub activated_cells: usize,
    pub loaded_cells: usize,
    pub unloaded_cells: usize,
    pub visible_actors: Vec<usize>,
    pub loaded_actors: Vec<usize>,
}

/// WorldPartition runtime spatial hash dividing partitioned actors into streamable cells.
#[derive(Clone, Debug, Default)]
pub struct UWorldPartitionRuntimeHashSet {
    pub partitions: Vec<FRuntimePartitionDesc>,
    pub cells: Vec<UWorldPartitionRuntimeCell>,
}

impl UWorldPartitionRuntimeHashSet {
    /// Read RuntimePartitionLHGrid / Persistent configuration from a WorldPartition map.
    pub fn read_from_map(bytes: &[u8], package: &FPackage) -> Result<Option<Self>, String> {
        let has_hash_set = package
            .exports
            .iter()
            .any(|e| package.object(e.class) == Ok("WorldPartitionRuntimeHashSet"));
        if !has_hash_set {
            return Ok(None);
        }
        let mut partitions = Vec::new();
        for exp in &package.exports {
            let cls = package.object(exp.class).unwrap_or("");
            if matches!(cls, "RuntimePartitionLHGrid" | "RuntimePartitionPersistent") {
                partitions.push(Self::read_partition(bytes, package, exp, cls)?);
            }
        }
        if partitions.is_empty() {
            partitions.push(FRuntimePartitionDesc::default());
        }
        Ok(Some(Self {
            partitions,
            cells: Vec::new(),
        }))
    }

    /// Decode one RuntimePartitionLHGrid or RuntimePartitionPersistent export.
    fn read_partition(
        bytes: &[u8],
        package: &FPackage,
        export: &FObjectExport,
        class: &str,
    ) -> Result<FRuntimePartitionDesc, String> {
        let tags = FPropertyTag::read(bytes, package, export)
            .map_err(|e| format!("RuntimePartition {}: {e}", export.name))?;
        let mut desc = FRuntimePartitionDesc {
            kind: if class == "RuntimePartitionPersistent" {
                ERuntimePartitionKind::Persistent
            } else {
                ERuntimePartitionKind::LHGrid
            },
            ..FRuntimePartitionDesc::default()
        };
        if let Some(tag) = tags.iter().find(|t| t.name == "Name") {
            desc.name = package.names.resolve(&mut FArchive::new(tag.data))?;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "CellSize") {
            desc.cell_size = FArchive::new(tag.data).i32("CellSize")?.max(1) as u32;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "LoadingRange") {
            desc.loading_range = f64::from(FArchive::new(tag.data).i32("LoadingRange")?.max(0));
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "bIs2D") {
            desc.is_2d = tag.flags & 16 != 0;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "bClientOnlyVisible") {
            desc.client_only_visible = tag.flags & 16 != 0;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "HLODIndex") {
            desc.hlod_index = Some(FArchive::new(tag.data).i32("HLODIndex")?);
        }
        Ok(desc)
    }

    /// Resolve matching partition grid settings for an actor's RuntimeGrid name.
    fn partition_for(&self, grid_name: Option<&str>) -> &FRuntimePartitionDesc {
        if let Some(grid) = grid_name.filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("None"))
            && let Some(found) = self
                .partitions
                .iter()
                .find(|p| p.hlod_index.is_none() && p.name.eq_ignore_ascii_case(grid))
        {
            return found;
        }
        self.partitions
            .iter()
            .find(|p| p.hlod_index.is_none() && p.kind == ERuntimePartitionKind::LHGrid)
            .unwrap_or(&self.partitions[0])
    }

    /// Partition actors into always-loaded and LHGrid spatial runtime cells.
    pub fn build_cells(&mut self, wp: &UWorldPartition) {
        self.cells.clear();
        if self.partitions.is_empty() {
            self.partitions.push(FRuntimePartitionDesc::default());
        }
        let mut persistent = Vec::new();
        let mut grid_buckets: BTreeMap<(String, [i32; 3], Vec<String>), Vec<usize>> =
            BTreeMap::new();
        for (i, actor) in wp.actors.iter().enumerate() {
            let part = self.partition_for(actor.runtime_grid.as_deref());
            if !actor.is_spatially_loaded || part.kind == ERuntimePartitionKind::Persistent {
                persistent.push(i);
                continue;
            }
            let pos = wp
                .transforms
                .get(i)
                .map_or(actor.relative.translation, |t| t.translation);
            let cell = f64::from(part.cell_size.max(1));
            let coords = [
                (pos[0] / cell).floor() as i32,
                (pos[1] / cell).floor() as i32,
                if part.is_2d {
                    0
                } else {
                    (pos[2] / cell).floor() as i32
                },
            ];
            let key = (part.name.clone(), coords, actor.data_layers.clone());
            grid_buckets.entry(key).or_default().push(i);
        }
        if !persistent.is_empty() {
            self.cells.push(Self::persistent_cell(wp, persistent));
        }
        for ((grid_name, coords, data_layers), actors) in grid_buckets {
            let part = self.partition_for(Some(&grid_name));
            self.cells.push(Self::spatial_cell(
                wp,
                grid_name,
                coords,
                part,
                data_layers,
                actors,
            ));
        }
    }

    /// Construct the non-spatially-loaded persistent runtime cell.
    fn persistent_cell(
        wp: &UWorldPartition,
        actor_indices: Vec<usize>,
    ) -> UWorldPartitionRuntimeCell {
        let (bounds_min, bounds_max) = Self::actor_bounds(wp, &actor_indices);
        UWorldPartitionRuntimeCell {
            name: "PersistentCell".to_owned(),
            grid_name: "Persistent".to_owned(),
            is_2d: true,
            is_spatially_loaded: false,
            bounds_min,
            bounds_max,
            cell_coords: [0; 3],
            loading_range: f64::INFINITY,
            data_layers: Vec::new(),
            actor_indices,
            state: EWorldPartitionRuntimeCellState::Activated,
        }
    }

    /// Construct one spatial grid cell with merged actor bounds and partition range.
    fn spatial_cell(
        wp: &UWorldPartition,
        grid_name: String,
        cell_coords: [i32; 3],
        part: &FRuntimePartitionDesc,
        data_layers: Vec<String>,
        actor_indices: Vec<usize>,
    ) -> UWorldPartitionRuntimeCell {
        let (bounds_min, bounds_max) = Self::actor_bounds(wp, &actor_indices);
        let name = format!(
            "{grid_name}_L0_X{}_Y{}_Z{}",
            cell_coords[0], cell_coords[1], cell_coords[2]
        );
        UWorldPartitionRuntimeCell {
            name,
            grid_name,
            is_2d: part.is_2d,
            is_spatially_loaded: true,
            bounds_min,
            bounds_max,
            cell_coords,
            loading_range: part.loading_range,
            data_layers,
            actor_indices,
            state: EWorldPartitionRuntimeCellState::Unloaded,
        }
    }

    /// Compute the enclosing world-space AABB for a list of actor indices.
    fn actor_bounds(wp: &UWorldPartition, indices: &[usize]) -> ([f64; 3], [f64; 3]) {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for &idx in indices {
            let t = wp
                .transforms
                .get(idx)
                .copied()
                .unwrap_or(wp.actors[idx].relative);
            let (c, dims) = wp.actors[idx]
                .runtime
                .as_ref()
                .or(wp.actors[idx].editor.as_ref())
                .map_or((t.translation, [1.; 3]), |b| b.world_box(t));
            for k in 0..3 {
                lo[k] = lo[k].min(c[k] - dims[k] * 0.5);
                hi[k] = hi[k].max(c[k] + dims[k] * 0.5);
            }
        }
        (lo, hi)
    }

    /// Evaluate cell states against streaming sources and active DataLayers.
    pub fn query_streaming(
        &mut self,
        sources: &[FWorldPartitionStreamingSource],
        data_layers: Option<&UDataLayerManager>,
        wp: &UWorldPartition,
    ) -> FWorldPartitionStreamingUpdate {
        let mut update = FWorldPartitionStreamingUpdate::default();
        for cell in &mut self.cells {
            if !cell.is_spatially_loaded {
                cell.state = EWorldPartitionRuntimeCellState::Activated;
                update.activated_cells += 1;
                Self::collect_persistent(cell, data_layers, wp, &mut update);
                continue;
            }
            let desired = Self::evaluate_cell_state(cell, sources, data_layers);
            cell.state = desired;
            match desired {
                EWorldPartitionRuntimeCellState::Activated => {
                    update.activated_cells += 1;
                    update.loaded_actors.extend_from_slice(&cell.actor_indices);
                    update.visible_actors.extend_from_slice(&cell.actor_indices);
                }
                EWorldPartitionRuntimeCellState::Loaded => {
                    update.loaded_cells += 1;
                    update.loaded_actors.extend_from_slice(&cell.actor_indices);
                }
                EWorldPartitionRuntimeCellState::Unloaded => update.unloaded_cells += 1,
            }
        }
        update
    }

    /// Resolve the desired runtime cell state from sources and active DataLayer overrides.
    fn evaluate_cell_state(
        cell: &UWorldPartitionRuntimeCell,
        sources: &[FWorldPartitionStreamingSource],
        data_layers: Option<&UDataLayerManager>,
    ) -> EWorldPartitionRuntimeCellState {
        if data_layers.is_some_and(|m| !m.is_actor_loaded(&cell.data_layers)) {
            return EWorldPartitionRuntimeCellState::Unloaded;
        }
        let mut desired = EWorldPartitionRuntimeCellState::Unloaded;
        for src in sources {
            if cell.distance_to_point(src.location) <= cell.loading_range {
                if src.target_state == EStreamingSourceTargetState::Activated {
                    desired = EWorldPartitionRuntimeCellState::Activated;
                    break;
                }
                desired = EWorldPartitionRuntimeCellState::Loaded;
            }
        }
        if desired == EWorldPartitionRuntimeCellState::Activated
            && data_layers.is_some_and(|m| !m.is_actor_visible(&cell.data_layers))
        {
            return EWorldPartitionRuntimeCellState::Loaded;
        }
        desired
    }

    /// Filter non-spatial actors individually against active DataLayer states.
    fn collect_persistent(
        cell: &UWorldPartitionRuntimeCell,
        data_layers: Option<&UDataLayerManager>,
        wp: &UWorldPartition,
        update: &mut FWorldPartitionStreamingUpdate,
    ) {
        for &idx in &cell.actor_indices {
            let layers = &wp.actors[idx].data_layers;
            let loaded = data_layers.is_none_or(|m| m.is_actor_loaded(layers));
            let visible = data_layers.is_none_or(|m| m.is_actor_visible(layers));
            if loaded {
                update.loaded_actors.push(idx);
            }
            if visible {
                update.visible_actors.push(idx);
            }
        }
    }
}
