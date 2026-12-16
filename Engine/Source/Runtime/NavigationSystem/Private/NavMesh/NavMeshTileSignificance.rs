/// 2D integer tile grid rectangle matching UE 6 FNavMeshTileGridExtent.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FNavMeshTileGridExtent {
    pub origin_x: i32,
    pub origin_y: i32,
    pub width: i32,
    pub height: i32,
}

impl FNavMeshTileGridExtent {
    pub const MAX_ALLOWED_NUM: i32 = 1 << 20;

    /// Total cell count `width * height`, or `0` when non-positive.
    pub fn num(&self) -> i32 {
        if self.width <= 0 || self.height <= 0 {
            0
        } else {
            self.width.saturating_mul(self.height)
        }
    }

    /// Convert local field coordinate `(x, y)` to a flat cell index.
    pub fn to_index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return None;
        }
        Some((y * self.width + x) as usize)
    }
}

/// Anchor point seeding the chamfer distance field matching UE 6 FNavMeshSignificanceAnchor.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FNavMeshSignificanceAnchor {
    pub coord_x: i32,
    pub coord_y: i32,
    pub penalty_in_tiles: i32,
}

/// Refresh configuration matching UE 6 FNavMeshTileSignificanceField::FRefreshParams.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FSignificanceRefreshParams {
    pub tile_extent: FNavMeshTileGridExtent,
    pub target_field_extent: i32,
    pub max_significance: i32,
}

impl Default for FSignificanceRefreshParams {
    /// Construct default refresh params (`target_field_extent = 128`, `max_significance = 32`).
    fn default() -> Self {
        Self {
            tile_extent: FNavMeshTileGridExtent::default(),
            target_field_extent: 128,
            max_significance: 32,
        }
    }
}

/// 2-pass 3-4 chamfer distance field ranking tile build significance matching UE 6 FNavMeshTileSignificanceField.
#[derive(Debug, Default, Clone)]
pub struct FNavMeshTileSignificanceField {
    pub tile_extent: FNavMeshTileGridExtent,
    pub field_extent: FNavMeshTileGridExtent,
    pub downsample_shift: i32,
    pub max_significance: u8,
    pub max_stored_distance: u8,
    pub distance_in_chamfer_units: Vec<u8>,
    pub changed_cells: Vec<usize>,
}

impl FNavMeshTileSignificanceField {
    pub const ORTHOGONAL_STEP_COST: u8 = 3;
    pub const DIAGONAL_STEP_COST: u8 = 4;
    pub const MAX_SUPPORTED_SIGNIFICANCE: i32 = 83;

    /// Compute the smallest power-of-two downsample shift fitting `longest_side` into `target_extent`.
    pub fn compute_downsample_shift(longest_side: i32, target_extent: i32) -> i32 {
        let target = target_extent.max(1);
        let mut shift = 0;
        while (longest_side >> shift) > target && shift < 30 {
            shift += 1;
        }
        shift
    }

    /// Recompute the 3-4 chamfer significance field from `anchors` and populate `changed_cells`.
    pub fn refresh(
        &mut self,
        params: FSignificanceRefreshParams,
        anchors: &[FNavMeshSignificanceAnchor],
    ) {
        self.changed_cells.clear();
        let clamped_max = params
            .max_significance
            .clamp(1, Self::MAX_SUPPORTED_SIGNIFICANCE);
        let new_max_sig = clamped_max as u8;
        let new_max_dist = new_max_sig.saturating_mul(Self::ORTHOGONAL_STEP_COST);
        let new_shift = Self::compute_downsample_shift(
            params.tile_extent.width.max(params.tile_extent.height),
            params.target_field_extent,
        );
        let factor = 1 << new_shift;
        let new_field = FNavMeshTileGridExtent {
            origin_x: 0,
            origin_y: 0,
            width: (params.tile_extent.width + factor - 1) >> new_shift,
            height: (params.tile_extent.height + factor - 1) >> new_shift,
        };
        let num_cells = new_field.num();
        if num_cells <= 0 || num_cells > FNavMeshTileGridExtent::MAX_ALLOWED_NUM {
            self.distance_in_chamfer_units.clear();
            self.max_significance = new_max_sig;
            self.max_stored_distance = new_max_dist;
            return;
        }

        let reshaped = num_cells as usize != self.distance_in_chamfer_units.len()
            || new_shift != self.downsample_shift
            || new_field.width != self.field_extent.width
            || params.tile_extent.origin_x != self.tile_extent.origin_x
            || params.tile_extent.origin_y != self.tile_extent.origin_y
            || new_max_dist != self.max_stored_distance;

        self.tile_extent = params.tile_extent;
        self.field_extent = new_field;
        self.downsample_shift = new_shift;
        self.max_significance = new_max_sig;
        self.max_stored_distance = new_max_dist;
        if reshaped {
            self.distance_in_chamfer_units =
                vec![new_max_dist.saturating_add(1); num_cells as usize];
        }

        let mut scratch = vec![new_max_dist; num_cells as usize];
        for anchor in anchors {
            let Some((fx, fy)) = self.tile_to_field_coord(anchor.coord_x, anchor.coord_y) else {
                continue;
            };
            let Some(idx) = self.field_extent.to_index(fx, fy) else {
                continue;
            };
            let clamped_pen = anchor.penalty_in_tiles.max(0);
            let pen_cells = if clamped_pen > 0 {
                (clamped_pen >> self.downsample_shift).max(1)
            } else {
                0
            };
            let dist = (pen_cells * i32::from(Self::ORTHOGONAL_STEP_COST))
                .min(i32::from(new_max_dist)) as u8;
            scratch[idx] = scratch[idx].min(dist);
        }

        let w = self.field_extent.width as usize;
        let h = self.field_extent.height as usize;
        // Forward 3-4 chamfer sweep.
        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                let mut v = scratch[idx];
                if x > 0 {
                    v = v.min(scratch[idx - 1].saturating_add(Self::ORTHOGONAL_STEP_COST));
                }
                if y > 0 {
                    v = v.min(scratch[idx - w].saturating_add(Self::ORTHOGONAL_STEP_COST));
                    if x > 0 {
                        v = v.min(scratch[idx - w - 1].saturating_add(Self::DIAGONAL_STEP_COST));
                    }
                    if x + 1 < w {
                        v = v.min(scratch[idx - w + 1].saturating_add(Self::DIAGONAL_STEP_COST));
                    }
                }
                scratch[idx] = v.min(new_max_dist);
            }
        }
        // Backward 3-4 chamfer sweep.
        for y in (0..h).rev() {
            for x in (0..w).rev() {
                let idx = y * w + x;
                let mut v = scratch[idx];
                if x + 1 < w {
                    v = v.min(scratch[idx + 1].saturating_add(Self::ORTHOGONAL_STEP_COST));
                }
                if y + 1 < h {
                    v = v.min(scratch[idx + w].saturating_add(Self::ORTHOGONAL_STEP_COST));
                    if x > 0 {
                        v = v.min(scratch[idx + w - 1].saturating_add(Self::DIAGONAL_STEP_COST));
                    }
                    if x + 1 < w {
                        v = v.min(scratch[idx + w + 1].saturating_add(Self::DIAGONAL_STEP_COST));
                    }
                }
                scratch[idx] = v.min(new_max_dist);
            }
        }

        for (i, &val) in scratch.iter().enumerate() {
            if self.distance_in_chamfer_units[i] != val {
                self.distance_in_chamfer_units[i] = val;
                self.changed_cells.push(i);
            }
        }
    }

    /// Map a tile coordinate `(tx, ty)` into downsampled field coordinates.
    pub fn tile_to_field_coord(&self, tx: i32, ty: i32) -> Option<(i32, i32)> {
        let rx = tx - self.tile_extent.origin_x;
        let ry = ty - self.tile_extent.origin_y;
        if rx < 0 || ry < 0 || rx >= self.tile_extent.width || ry >= self.tile_extent.height {
            return None;
        }
        Some((rx >> self.downsample_shift, ry >> self.downsample_shift))
    }

    /// Return integer significance bucket (`0..=max_significance`) for tile `(tx, ty)`.
    pub fn get_tile_significance(&self, tx: i32, ty: i32) -> u8 {
        let Some((fx, fy)) = self.tile_to_field_coord(tx, ty) else {
            return 0;
        };
        let Some(idx) = self.field_extent.to_index(fx, fy) else {
            return 0;
        };
        let Some(&dist) = self.distance_in_chamfer_units.get(idx) else {
            return 0;
        };
        let steps = dist / Self::ORTHOGONAL_STEP_COST;
        self.max_significance.saturating_sub(steps)
    }
}
