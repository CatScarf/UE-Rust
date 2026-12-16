use crate::navigation_nav_local_grid_data::FNavLocalGridData;
use ue_core::transform::FVector;

/// Manager merging overlapping local obstacle grids and answering local A* queries matching UE 6 UNavLocalGridManager.
#[derive(Debug, Clone)]
pub struct UNavLocalGridManager {
    pub cell_size: f32,
    pub source_grids: Vec<FNavLocalGridData>,
    pub combined_grids: Vec<FNavLocalGridData>,
    pub next_grid_id: i32,
    pub version_num: i32,
    pub needs_rebuild: bool,
}

impl Default for UNavLocalGridManager {
    /// Construct a local grid manager with UE 6 default `cell_size = 50.0`.
    fn default() -> Self {
        Self {
            cell_size: 50.0,
            source_grids: Vec::new(),
            combined_grids: Vec::new(),
            next_grid_id: 1,
            version_num: 0,
            needs_rebuild: false,
        }
    }
}

impl UNavLocalGridManager {
    /// Update `cell_size` when no source grids are active matching UE 6 SetCellSize.
    pub fn set_cell_size(&mut self, cell_size: f32) -> bool {
        if self.source_grids.is_empty() {
            self.cell_size = cell_size.max(1.0);
            return true;
        }
        false
    }

    /// Add a local obstacle grid, optionally rebuilding combined grids immediately, returning its grid ID.
    pub fn add_grid_data(&mut self, mut grid: FNavLocalGridData, update: bool) -> i32 {
        let id = self.next_grid_id;
        self.next_grid_id += 1;
        grid.grid_id = id;
        self.source_grids.push(grid);
        self.needs_rebuild = true;
        if update {
            self.rebuild_grids();
        }
        id
    }

    /// Remove source grid `grid_id` and mark combined grids dirty.
    pub fn remove_grid_data(&mut self, grid_id: i32, update: bool) -> bool {
        let Some(pos) = self.source_grids.iter().position(|g| g.grid_id == grid_id) else {
            return false;
        };
        self.source_grids.remove(pos);
        self.needs_rebuild = true;
        if update {
            self.rebuild_grids();
        }
        true
    }

    /// Merge overlapping source grids into connected combined grids matching UE 6 RebuildGrids.
    pub fn rebuild_grids(&mut self) {
        if !self.needs_rebuild {
            return;
        }
        self.needs_rebuild = false;
        self.combined_grids.clear();
        self.version_num += 1;
        let n = self.source_grids.len();
        if n == 0 {
            return;
        }
        let mut parent: Vec<usize> = (0..n).collect();
        let mut bounds: Vec<_> = self.source_grids.iter().map(|g| g.world_bounds).collect();
        for _ in 0..(n * n) {
            let mut merged_any = false;
            for i in 0..n {
                if parent[i] != i {
                    continue;
                }
                for j in (i + 1)..n {
                    if parent[j] == j && bounds[i].intersects(&bounds[j]) {
                        let bj = bounds[j];
                        bounds[i].contain_box(&bj);
                        parent[j] = i;
                        merged_any = true;
                    }
                }
            }
            if !merged_any {
                break;
            }
        }
        for root in 0..n {
            if parent[root] != root {
                continue;
            }
            let group: Vec<FNavLocalGridData> = (0..n)
                .filter(|&i| find_root(&parent, i) == root)
                .map(|i| self.source_grids[i].clone())
                .collect();
            self.combined_grids
                .push(FNavLocalGridData::combine(&group, self.cell_size));
        }
    }

    /// Find a local obstacle-avoiding path from `start` to `end` inside any combined grid containing both.
    pub fn find_path(&self, start: FVector, end: FVector) -> Option<Vec<FVector>> {
        for grid in &self.combined_grids {
            if grid.get_cell_coords(start).is_some() && grid.get_cell_coords(end).is_some() {
                return grid.find_path(start, end);
            }
        }
        None
    }
}

/// Resolve root representative in a parent-pointer array.
fn find_root(parent: &[usize], mut idx: usize) -> usize {
    while parent[idx] != idx {
        idx = parent[idx];
    }
    idx
}
