use navigation_system::navigation_system_types::FNavBox;
use std::collections::{BTreeMap, BinaryHeap};
use ue_core::transform::FVector;

/// Priority node for 2D local-grid A* pathfinding.
#[derive(Debug, Clone, Copy, PartialEq)]
struct FGridAStarNode {
    f_score: f64,
    g_score: f64,
    cell: (i32, i32),
}

impl Eq for FGridAStarNode {}

impl Ord for FGridAStarNode {
    /// Min-heap ordering by `f_score`, then cell coordinates.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other
            .f_score
            .total_cmp(&self.f_score)
            .then_with(|| other.cell.cmp(&self.cell))
    }
}

impl PartialOrd for FGridAStarNode {
    /// Delegate partial ordering to total ordering.
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// 2D obstacle occupancy grid with local A* pathfinding matching UE 6 FNavLocalGridData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FNavLocalGridData {
    pub grid_id: i32,
    pub cell_size: f32,
    pub origin: FVector,
    pub origin_world_coord: [i32; 3],
    pub width: usize,
    pub height: usize,
    pub world_bounds: FNavBox,
    pub cells: Vec<u8>,
    pub last_access_time: f64,
}

impl FNavLocalGridData {
    /// Construct a grid snapped to `cell_size` centered at `center` with 2D half-extents `(extent_x, extent_y)`.
    pub fn new(center: FVector, extent_x: f32, extent_y: f32, cell_size: f32) -> Self {
        let cs = f64::from(cell_size.max(1.0));
        let snapped = [
            (center[0] / cs).round() * cs,
            (center[1] / cs).round() * cs,
            (center[2] / cs).round() * cs,
        ];
        let min = [
            snapped[0] - f64::from(extent_x),
            snapped[1] - f64::from(extent_y),
            snapped[2],
        ];
        let max = [
            snapped[0] + f64::from(extent_x),
            snapped[1] + f64::from(extent_y),
            snapped[2],
        ];
        let width = (((max[0] - min[0]) / cs).ceil() as usize).max(1);
        let height = (((max[1] - min[1]) / cs).ceil() as usize).max(1);
        Self {
            grid_id: 0,
            cell_size: cs as f32,
            origin: min,
            origin_world_coord: [
                (min[0] / cs).trunc() as i32,
                (min[1] / cs).trunc() as i32,
                (min[2] / cs).trunc() as i32,
            ],
            width,
            height,
            world_bounds: FNavBox::new(min, max),
            cells: vec![0u8; width * height],
            last_access_time: 0.0,
        }
    }

    /// Merge multiple overlapping local grids into a single combined grid matching UE 6 constructor.
    pub fn combine(sources: &[Self], cell_size: f32) -> Self {
        if sources.is_empty() {
            return Self::default();
        }
        let mut combined_bounds = FNavBox::default();
        for g in sources {
            combined_bounds.contain_box(&g.world_bounds);
        }
        let center = combined_bounds.center();
        let ext = combined_bounds.extent();
        let mut out = Self::new(center, ext[0] as f32, ext[1] as f32, cell_size);
        for y in 0..out.height {
            for x in 0..out.width {
                let gx = out.origin_world_coord[0] + x as i32;
                let gy = out.origin_world_coord[1] + y as i32;
                let blocked = sources.iter().any(|src| {
                    src.get_cell_index_from_global_coords_2d(gx, gy)
                        .is_some_and(|idx| src.cells[idx] != 0)
                });
                if blocked {
                    out.cells[y * out.width + x] = 1;
                }
            }
        }
        out
    }

    /// Map global integer grid coordinates `(gx, gy)` to a local cell index.
    pub fn get_cell_index_from_global_coords_2d(&self, gx: i32, gy: i32) -> Option<usize> {
        let lx = gx - self.origin_world_coord[0];
        let ly = gy - self.origin_world_coord[1];
        if lx >= 0 && ly >= 0 && (lx as usize) < self.width && (ly as usize) < self.height {
            Some((ly as usize) * self.width + (lx as usize))
        } else {
            None
        }
    }

    /// Map a 3D world point to local cell coordinates `(cx, cy)`.
    pub fn get_cell_coords(&self, world_pos: FVector) -> Option<(i32, i32)> {
        let cs = f64::from(self.cell_size.max(1.0));
        let cx = ((world_pos[0] - self.origin[0]) / cs).floor() as i32;
        let cy = ((world_pos[1] - self.origin[1]) / cs).floor() as i32;
        if cx >= 0 && cy >= 0 && (cx as usize) < self.width && (cy as usize) < self.height {
            Some((cx, cy))
        } else {
            None
        }
    }

    /// Return the 3D world center of cell `(cx, cy)`.
    pub fn get_world_cell_center(&self, cx: i32, cy: i32) -> FVector {
        let cs = f64::from(self.cell_size.max(1.0));
        [
            self.origin[0] + (f64::from(cx) + 0.5) * cs,
            self.origin[1] + (f64::from(cy) + 0.5) * cs,
            self.origin[2],
        ]
    }

    /// Mark the cell containing `point` as occupied (`1`).
    pub fn mark_point_obstacle(&mut self, point: FVector) {
        if let Some((cx, cy)) = self.get_cell_coords(point) {
            self.cells[(cy as usize) * self.width + (cx as usize)] = 1;
        }
    }

    /// Mark all cells overlapped by axis-aligned box `(center, extent)` as occupied (`1`).
    pub fn mark_box_obstacle(&mut self, center: FVector, extent: FVector) {
        let cs = f64::from(self.cell_size.max(1.0));
        let min_x = (((center[0] - extent[0] - self.origin[0]) / cs).floor() as i32)
            .clamp(0, self.width as i32 - 1);
        let max_x = (((center[0] + extent[0] - self.origin[0]) / cs).floor() as i32)
            .clamp(0, self.width as i32 - 1);
        let min_y = (((center[1] - extent[1] - self.origin[1]) / cs).floor() as i32)
            .clamp(0, self.height as i32 - 1);
        let max_y = (((center[1] + extent[1] - self.origin[1]) / cs).floor() as i32)
            .clamp(0, self.height as i32 - 1);
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                self.cells[(y as usize) * self.width + (x as usize)] = 1;
            }
        }
    }

    /// Run 8-connected A* pathfinding across unoccupied grid cells from `start` to `end`.
    pub fn find_path(&self, start: FVector, end: FVector) -> Option<Vec<FVector>> {
        let start_c = self.get_cell_coords(start)?;
        let end_c = self.get_cell_coords(end)?;
        let mut g_scores = BTreeMap::new();
        let mut parents = BTreeMap::new();
        let mut open = BinaryHeap::new();
        g_scores.insert(start_c, 0.0f64);
        open.push(FGridAStarNode {
            f_score: octile(start_c, end_c),
            g_score: 0.0,
            cell: start_c,
        });

        while let Some(cur) = open.pop() {
            if cur.cell == end_c {
                let mut rev = vec![end_c];
                let mut w = end_c;
                while let Some(&p) = parents.get(&w) {
                    rev.push(p);
                    w = p;
                }
                rev.reverse();
                return Some(
                    rev.into_iter()
                        .map(|(x, y)| self.get_world_cell_center(x, y))
                        .collect(),
                );
            }
            if g_scores
                .get(&cur.cell)
                .is_some_and(|&best| cur.g_score > best)
            {
                continue;
            }
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = cur.cell.0 + dx;
                    let ny = cur.cell.1 + dy;
                    if nx < 0
                        || ny < 0
                        || (nx as usize) >= self.width
                        || (ny as usize) >= self.height
                    {
                        continue;
                    }
                    if self.cells[(ny as usize) * self.width + (nx as usize)] != 0 {
                        continue;
                    }
                    let step = if dx != 0 && dy != 0 {
                        std::f64::consts::SQRT_2
                    } else {
                        1.0
                    };
                    let ng = cur.g_score + step;
                    let nbr = (nx, ny);
                    if g_scores.get(&nbr).is_none_or(|&old| ng < old) {
                        g_scores.insert(nbr, ng);
                        parents.insert(nbr, cur.cell);
                        open.push(FGridAStarNode {
                            f_score: ng + octile(nbr, end_c),
                            g_score: ng,
                            cell: nbr,
                        });
                    }
                }
            }
        }
        None
    }
}

/// Octile admissible grid heuristic.
fn octile(a: (i32, i32), b: (i32, i32)) -> f64 {
    let dx = f64::from((a.0 - b.0).abs());
    let dy = f64::from((a.1 - b.1).abs());
    let min = dx.min(dy);
    let max = dx.max(dy);
    max + (std::f64::consts::SQRT_2 - 1.0) * min
}
