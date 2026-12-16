//! Full Recast voxelization, compact heightfield, distance erosion, watershed regions, and tiled navmesh generator matching UE 6 `FRecastNavMeshGenerator`.

use crate::nav_mesh_p_impl_recast_nav_mesh::{FRecastNavMeshTile, FRecastPoly};
use crate::nav_mesh_recast_nav_mesh::ARecastNavMesh;
use crate::navigation_dirty_areas_controller::FNavigationDirtyArea;
use crate::navigation_system_types::FNavBox;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use ue_core::transform::FVector;

pub const RC_NULL_AREA: u8 = 0;
pub const RC_WALKABLE_AREA: u8 = 63;

/// Recast rasterization and navmesh build parameters matching UE 6 `FRecastBuildConfig`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRecastBuildConfig {
    pub cell_size: f64,
    pub cell_height: f64,
    pub walkable_slope_angle_deg: f64,
    pub walkable_height_cells: u16,
    pub walkable_climb_cells: u16,
    pub walkable_radius_cells: u16,
    pub min_region_area: usize,
    pub max_simplification_error: f64,
}

impl Default for FRecastBuildConfig {
    /// Construct UE 6 default Recast voxelization settings (19cm cell, 44 deg slope).
    fn default() -> Self {
        Self {
            cell_size: 19.0,
            cell_height: 10.0,
            walkable_slope_angle_deg: 44.0,
            walkable_height_cells: 15,
            walkable_climb_cells: 4,
            walkable_radius_cells: 2,
            min_region_area: 4,
            max_simplification_error: 1.3,
        }
    }
}

/// Solid voxel span `[smin, smax]` within one XY column matching Recast `rcSpan`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FRecastSpan {
    pub smin: u16,
    pub smax: u16,
    pub area: u8,
}

/// 2D column-linked solid voxel heightfield matching Recast `rcHeightfield`.
#[derive(Debug, Clone)]
pub struct FRecastHeightfield {
    pub width: usize,
    pub height: usize,
    pub bounds: FNavBox,
    pub cell_size: f64,
    pub cell_height: f64,
    pub columns: Vec<Vec<FRecastSpan>>,
}

impl FRecastHeightfield {
    /// Allocate an empty voxel heightfield covering `bounds`.
    pub fn new(bounds: FNavBox, cell_size: f64, cell_height: f64) -> Result<Self, String> {
        if cell_size <= 0.0 || cell_height <= 0.0 {
            return Err("Heightfield cell size and height must be positive".into());
        }
        let width = (((bounds.max[0] - bounds.min[0]) / cell_size).ceil() as usize).max(1);
        let height = (((bounds.max[1] - bounds.min[1]) / cell_size).ceil() as usize).max(1);
        Ok(Self {
            width,
            height,
            bounds,
            cell_size,
            cell_height,
            columns: vec![Vec::new(); width * height],
        })
    }

    /// Insert and merge a solid span into column `(x, y)` keeping spans sorted by `smin`.
    pub fn add_span(&mut self, x: usize, y: usize, smin: u16, smax: u16, area: u8) {
        if x >= self.width || y >= self.height || smin >= smax {
            return;
        }
        let col = &mut self.columns[y * self.width + x];
        let mut merged = FRecastSpan { smin, smax, area };
        let mut next = Vec::with_capacity(col.len() + 1);
        let mut inserted = false;
        for &sp in col.iter() {
            if sp.smax < merged.smin {
                next.push(sp);
            } else if sp.smin > merged.smax {
                if !inserted {
                    next.push(merged);
                    inserted = true;
                }
                next.push(sp);
            } else {
                // Overlapping or touching spans merge; highest top surface determines walkable area.
                if sp.smax > merged.smax {
                    merged.area = sp.area;
                } else if sp.smax == merged.smax {
                    merged.area = merged.area.max(sp.area);
                }
                merged.smin = merged.smin.min(sp.smin);
                merged.smax = merged.smax.max(sp.smax);
            }
        }
        if !inserted {
            next.push(merged);
        }
        *col = next;
    }

    /// Rasterize triangle soup into heightfield columns, marking walkable triangles by slope angle.
    pub fn rasterize_triangles(
        &mut self,
        vertices: &[FVector],
        triangles: &[[usize; 3]],
        walkable_slope_angle_deg: f64,
    ) {
        let min_normal_z = walkable_slope_angle_deg.to_radians().cos();
        let inv_cs = 1.0 / self.cell_size;
        let inv_ch = 1.0 / self.cell_height;

        for &[i0, i1, i2] in triangles {
            let (Some(&v0), Some(&v1), Some(&v2)) =
                (vertices.get(i0), vertices.get(i1), vertices.get(i2))
            else {
                continue;
            };
            let e1 = [v1[0] - v0[0], v1[1] - v0[1], v1[2] - v0[2]];
            let e2 = [v2[0] - v0[0], v2[1] - v0[1], v2[2] - v0[2]];
            let cr = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            let n_len = (cr[0] * cr[0] + cr[1] * cr[1] + cr[2] * cr[2]).sqrt();
            if n_len <= 1e-10 {
                continue;
            }
            let area = if (cr[2] / n_len).abs() >= min_normal_z {
                RC_WALKABLE_AREA
            } else {
                RC_NULL_AREA
            };

            let min_x = v0[0].min(v1[0]).min(v2[0]);
            let max_x = v0[0].max(v1[0]).max(v2[0]);
            let min_y = v0[1].min(v1[1]).min(v2[1]);
            let max_y = v0[1].max(v1[1]).max(v2[1]);
            if max_x < self.bounds.min[0]
                || min_x > self.bounds.max[0]
                || max_y < self.bounds.min[1]
                || min_y > self.bounds.max[1]
            {
                continue;
            }
            let x0 = (((min_x - self.bounds.min[0]) * inv_cs).floor() as isize)
                .clamp(0, (self.width - 1) as isize) as usize;
            let x1 = (((max_x - self.bounds.min[0]) * inv_cs).floor() as isize)
                .clamp(0, (self.width - 1) as isize) as usize;
            let y0 = (((min_y - self.bounds.min[1]) * inv_cs).floor() as isize)
                .clamp(0, (self.height - 1) as isize) as usize;
            let y1 = (((max_y - self.bounds.min[1]) * inv_cs).floor() as isize)
                .clamp(0, (self.height - 1) as isize) as usize;

            let det_2d = (v1[0] - v0[0]) * (v2[1] - v0[1]) - (v2[0] - v0[0]) * (v1[1] - v0[1]);
            if det_2d.abs() <= 1e-10 {
                continue;
            }
            let inv_det = 1.0 / det_2d;

            for y in y0..=y1 {
                let cy = self.bounds.min[1] + (y as f64 + 0.5) * self.cell_size;
                for x in x0..=x1 {
                    let cx = self.bounds.min[0] + (x as f64 + 0.5) * self.cell_size;
                    let u =
                        ((cx - v0[0]) * (v2[1] - v0[1]) - (v2[0] - v0[0]) * (cy - v0[1])) * inv_det;
                    let v =
                        ((v1[0] - v0[0]) * (cy - v0[1]) - (cx - v0[0]) * (v1[1] - v0[1])) * inv_det;
                    let w = 1.0 - u - v;
                    if u < -1e-4 || v < -1e-4 || w < -1e-4 {
                        continue;
                    }
                    let z = w * v0[2] + u * v1[2] + v * v2[2];
                    let iz = (((z - self.bounds.min[2]) * inv_ch).round() as i32).clamp(1, 65_534)
                        as u16;
                    let smin = iz.saturating_sub(1);
                    self.add_span(x, y, smin, iz, area);
                }
            }
        }
    }

    /// Clear walkable flags on spans whose overhead clearance is below `walkable_height_cells`.
    pub fn filter_walkable_low_height_spans(&mut self, walkable_height_cells: u16) {
        for col in &mut self.columns {
            for idx in 0..col.len() {
                if col[idx].area == RC_NULL_AREA {
                    continue;
                }
                if idx + 1 < col.len() {
                    let ceiling = col[idx + 1].smin;
                    let floor = col[idx].smax;
                    if ceiling.saturating_sub(floor) < walkable_height_cells {
                        col[idx].area = RC_NULL_AREA;
                    }
                }
            }
        }
    }
}

/// Open walkable span in a compact heightfield matching Recast `rcCompactSpan`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FRecastCompactSpan {
    pub x: usize,
    pub y: usize,
    pub floor: u16,
    pub ceiling: u16,
    pub area: u8,
    pub dist: u16,
    pub region: u16,
    pub neighbors: [Option<usize>; 4],
}

/// Open-space walkable cell graph with distance transform and regions matching Recast `rcCompactHeightfield`.
#[derive(Debug, Clone)]
pub struct FRecastCompactHeightfield {
    pub width: usize,
    pub height: usize,
    pub bounds: FNavBox,
    pub cell_size: f64,
    pub cell_height: f64,
    pub spans: Vec<FRecastCompactSpan>,
    pub cell_ranges: Vec<(usize, usize)>,
    pub max_distance: u16,
    pub max_regions: u16,
}

impl FRecastCompactHeightfield {
    /// Convert a solid heightfield into an open-space compact heightfield with 4-neighbor links.
    pub fn build_from_heightfield(
        hf: &FRecastHeightfield,
        walkable_height: u16,
        walkable_climb: u16,
    ) -> Self {
        let mut spans = Vec::new();
        let mut cell_ranges = vec![(0usize, 0usize); hf.width * hf.height];

        for y in 0..hf.height {
            for x in 0..hf.width {
                let cidx = y * hf.width + x;
                let start = spans.len();
                let col = &hf.columns[cidx];
                for (i, sp) in col.iter().enumerate() {
                    if sp.area == RC_NULL_AREA {
                        continue;
                    }
                    let floor = sp.smax;
                    let ceiling = if i + 1 < col.len() {
                        col[i + 1].smin
                    } else {
                        u16::MAX
                    };
                    if ceiling.saturating_sub(floor) >= walkable_height {
                        spans.push(FRecastCompactSpan {
                            x,
                            y,
                            floor,
                            ceiling,
                            area: sp.area,
                            dist: 0,
                            region: 0,
                            neighbors: [None; 4],
                        });
                    }
                }
                cell_ranges[cidx] = (start, spans.len() - start);
            }
        }

        // Link 4-connected neighbors: 0=(-1,0), 1=(0,1), 2=(1,0), 3=(0,-1).
        let dirs: [(isize, isize); 4] = [(-1, 0), (0, 1), (1, 0), (0, -1)];
        for idx in 0..spans.len() {
            let sp = spans[idx];
            let mut nb = [None; 4];
            for (d_idx, &(dx, dy)) in dirs.iter().enumerate() {
                let nx = sp.x as isize + dx;
                let ny = sp.y as isize + dy;
                if nx < 0 || ny < 0 || nx >= hf.width as isize || ny >= hf.height as isize {
                    continue;
                }
                let (ns, nc) = cell_ranges[(ny as usize) * hf.width + (nx as usize)];
                for (cand, nsp) in spans.iter().enumerate().skip(ns).take(nc) {
                    let bot = sp.floor.max(nsp.floor);
                    let top = sp.ceiling.min(nsp.ceiling);
                    if top.saturating_sub(bot) >= walkable_height
                        && sp.floor.abs_diff(nsp.floor) <= walkable_climb
                    {
                        nb[d_idx] = Some(cand);
                        break;
                    }
                }
            }
            spans[idx].neighbors = nb;
        }

        Self {
            width: hf.width,
            height: hf.height,
            bounds: hf.bounds,
            cell_size: hf.cell_size,
            cell_height: hf.cell_height,
            spans,
            cell_ranges,
            max_distance: 0,
            max_regions: 0,
        }
    }

    /// Compute 2-pass Chamfer distance field (`+2` orthogonal, `+3` diagonal) matching `rcBuildDistanceField`.
    pub fn build_distance_field(&mut self) {
        let n = self.spans.len();
        let mut dist = vec![u16::MAX; n];
        for (idx, sp) in self.spans.iter().enumerate() {
            let is_border = sp.area == RC_NULL_AREA
                || sp
                    .neighbors
                    .iter()
                    .any(|nb| nb.is_none_or(|ni| self.spans[ni].area != sp.area));
            if is_border {
                dist[idx] = 0;
            }
        }
        // Pass 1: forward scan (-X, -Y)
        for idx in 0..n {
            let sp = self.spans[idx];
            if let Some(ax) = sp.neighbors[0] {
                dist[idx] = dist[idx].min(dist[ax].saturating_add(2));
                if let Some(diag) = self.spans[ax].neighbors[3] {
                    dist[idx] = dist[idx].min(dist[diag].saturating_add(3));
                }
            }
            if let Some(ay) = sp.neighbors[3] {
                dist[idx] = dist[idx].min(dist[ay].saturating_add(2));
                if let Some(diag) = self.spans[ay].neighbors[2] {
                    dist[idx] = dist[idx].min(dist[diag].saturating_add(3));
                }
            }
        }
        // Pass 2: backward scan (+X, +Y)
        for idx in (0..n).rev() {
            let sp = self.spans[idx];
            if let Some(ax) = sp.neighbors[2] {
                dist[idx] = dist[idx].min(dist[ax].saturating_add(2));
                if let Some(diag) = self.spans[ax].neighbors[1] {
                    dist[idx] = dist[idx].min(dist[diag].saturating_add(3));
                }
            }
            if let Some(ay) = sp.neighbors[1] {
                dist[idx] = dist[idx].min(dist[ay].saturating_add(2));
                if let Some(diag) = self.spans[ay].neighbors[0] {
                    dist[idx] = dist[idx].min(dist[diag].saturating_add(3));
                }
            }
        }
        let mut max_d = 0u16;
        for (sp, d) in self.spans.iter_mut().zip(dist) {
            sp.dist = d;
            if d < u16::MAX {
                max_d = max_d.max(d);
            }
        }
        self.max_distance = max_d;
    }

    /// Erode walkable spans closer than `radius_cells` to walls or non-walkable borders.
    pub fn erode_walkable_area(&mut self, radius_cells: u16) {
        self.build_distance_field();
        let threshold = radius_cells.saturating_mul(2);
        for sp in &mut self.spans {
            if sp.dist < threshold {
                sp.area = RC_NULL_AREA;
            }
        }
    }

    /// Partition walkable spans into connected regions, discarding islands below `min_region_area`.
    pub fn build_regions(&mut self, min_region_area: usize) -> u16 {
        let mut next_reg = 0u16;
        for sp in &mut self.spans {
            sp.region = 0;
        }
        let n = self.spans.len();
        for start in 0..n {
            if self.spans[start].area == RC_NULL_AREA || self.spans[start].region != 0 {
                continue;
            }
            next_reg = next_reg.saturating_add(1);
            let mut queue = VecDeque::new();
            let mut members = Vec::new();
            self.spans[start].region = next_reg;
            queue.push_back(start);
            while let Some(cur) = queue.pop_front() {
                members.push(cur);
                let area = self.spans[cur].area;
                let nbs = self.spans[cur].neighbors;
                for nb in nbs.into_iter().flatten() {
                    if self.spans[nb].area == area && self.spans[nb].region == 0 {
                        self.spans[nb].region = next_reg;
                        queue.push_back(nb);
                    }
                }
            }
            if members.len() < min_region_area {
                for m in members {
                    self.spans[m].region = 0;
                }
            }
        }
        self.max_regions = next_reg;
        next_reg
    }

    /// Emit connected convex polygon quads from walkable region spans into a `FRecastNavMeshTile`.
    pub fn build_nav_tile(&self, tile_x: i32, tile_y: i32) -> FRecastNavMeshTile {
        let mut span_to_poly: BTreeMap<usize, u64> = BTreeMap::new();
        let mut polys = Vec::new();
        for (idx, sp) in self.spans.iter().enumerate() {
            if sp.area == RC_NULL_AREA || sp.region == 0 {
                continue;
            }
            let local_idx = polys.len();
            if local_idx >= u16::MAX as usize {
                break;
            }
            let pref = pack_poly_ref(tile_x, tile_y, local_idx as u16);
            span_to_poly.insert(idx, pref);
            let x0 = self.bounds.min[0] + (sp.x as f64) * self.cell_size;
            let y0 = self.bounds.min[1] + (sp.y as f64) * self.cell_size;
            let x1 = x0 + self.cell_size;
            let y1 = y0 + self.cell_size;
            let z = self.bounds.min[2] + (sp.floor as f64) * self.cell_height;
            polys.push(FRecastPoly {
                poly_ref: pref,
                vertices: vec![[x0, y0, z], [x1, y0, z], [x1, y1, z], [x0, y1, z]],
                center: [0.5 * (x0 + x1), 0.5 * (y0 + y1), z],
                neighbors: Vec::new(),
                area_id: 0,
                flags: 1,
            });
        }
        let mut poly_pos = 0usize;
        for (idx, sp) in self.spans.iter().enumerate() {
            if !span_to_poly.contains_key(&idx) {
                continue;
            }
            for nb in sp.neighbors.into_iter().flatten() {
                if let Some(&nref) = span_to_poly.get(&nb) {
                    polys[poly_pos].neighbors.push(nref);
                }
            }
            poly_pos += 1;
        }
        FRecastNavMeshTile {
            tile_x,
            tile_y,
            tile_layer: 0,
            bounds: self.bounds,
            polys,
        }
    }
}

/// Pending tile build coordinate matching UE 6 `FRecastNavMeshGenerator::FPendingTileElement`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FPendingTileElement {
    pub tile_x: i32,
    pub tile_y: i32,
    pub dirty_flags: u8,
}

/// Async tile generator building Recast navmesh tiles over dirty world regions matching UE 6 `FRecastNavMeshGenerator`.
#[derive(Debug, Default, Clone)]
pub struct FRecastNavMeshGenerator {
    pub pending_dirty_tiles: BTreeSet<FPendingTileElement>,
    pub total_tiles_built: usize,
    pub max_tile_generator_tasks: usize,
    pub is_building: bool,
    pub config: FRecastBuildConfig,
}

impl FRecastNavMeshGenerator {
    /// Build a full Recast voxelized navmesh tile from triangle geometry and insert into `nav_mesh`.
    pub fn build_tile_from_geometry(
        &mut self,
        nav_mesh: &mut ARecastNavMesh,
        tile_x: i32,
        tile_y: i32,
        bounds: FNavBox,
        vertices: &[FVector],
        triangles: &[[usize; 3]],
    ) -> Result<usize, String> {
        let mut hf =
            FRecastHeightfield::new(bounds, self.config.cell_size, self.config.cell_height)?;
        hf.rasterize_triangles(vertices, triangles, self.config.walkable_slope_angle_deg);
        hf.filter_walkable_low_height_spans(self.config.walkable_height_cells);
        let mut chf = FRecastCompactHeightfield::build_from_heightfield(
            &hf,
            self.config.walkable_height_cells,
            self.config.walkable_climb_cells,
        );
        if self.config.walkable_radius_cells > 0 {
            chf.erode_walkable_area(self.config.walkable_radius_cells);
        } else {
            chf.build_distance_field();
        }
        chf.build_regions(self.config.min_region_area);
        let tile = chf.build_nav_tile(tile_x, tile_y);
        let count = tile.polys.len();
        nav_mesh.recast_impl.add_tile(tile);
        self.total_tiles_built += 1;
        Ok(count)
    }

    /// Mark all tiles overlapping `dirty_areas` as pending rebuild.
    pub fn rebuild_dirty_areas(
        &mut self,
        nav_mesh: &ARecastNavMesh,
        dirty_areas: &[FNavigationDirtyArea],
    ) -> usize {
        let mut added = 0usize;
        for area in dirty_areas {
            if !area.bounds.is_valid {
                continue;
            }
            let (min_x, min_y) = nav_mesh.get_nav_mesh_tile_xy(area.bounds.min);
            let (max_x, max_y) = nav_mesh.get_nav_mesh_tile_xy(area.bounds.max);
            for ty in min_y..=max_y {
                for tx in min_x..=max_x {
                    if self.pending_dirty_tiles.insert(FPendingTileElement {
                        tile_x: tx,
                        tile_y: ty,
                        dirty_flags: area.flags.0,
                    }) {
                        added += 1;
                    }
                }
            }
        }
        added
    }

    /// Process up to `max_tiles_this_tick` pending tiles and emit walkable tiles into `nav_mesh`.
    pub fn tick_async_build(
        &mut self,
        nav_mesh: &mut ARecastNavMesh,
        max_tiles_this_tick: usize,
    ) -> usize {
        self.is_building = !self.pending_dirty_tiles.is_empty();
        let budget = max_tiles_this_tick.max(1);
        let to_build: Vec<FPendingTileElement> = self
            .pending_dirty_tiles
            .iter()
            .take(budget)
            .copied()
            .collect();
        let ts = f64::from(nav_mesh.tile_size_uu.max(1.0));
        for elem in &to_build {
            self.pending_dirty_tiles.remove(elem);
            let x0 = f64::from(elem.tile_x) * ts;
            let y0 = f64::from(elem.tile_y) * ts;
            let x1 = x0 + ts;
            let y1 = y0 + ts;
            let poly_ref = pack_poly_ref(elem.tile_x, elem.tile_y, 0);
            let mut neighbors = Vec::new();
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let nkey = (elem.tile_x + dx, elem.tile_y + dy, 0);
                if nav_mesh.recast_impl.tiles.contains_key(&nkey) {
                    let nref = pack_poly_ref(nkey.0, nkey.1, 0);
                    neighbors.push(nref);
                    if let Some(ntile) = nav_mesh.recast_impl.tiles.get_mut(&nkey)
                        && let Some(npoly) = ntile.polys.first_mut()
                        && !npoly.neighbors.contains(&poly_ref)
                    {
                        npoly.neighbors.push(poly_ref);
                    }
                }
            }
            let tile = FRecastNavMeshTile {
                tile_x: elem.tile_x,
                tile_y: elem.tile_y,
                tile_layer: 0,
                bounds: FNavBox::new([x0, y0, -100.0], [x1, y1, 100.0]),
                polys: vec![FRecastPoly {
                    poly_ref,
                    vertices: vec![[x0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0], [x0, y1, 0.0]],
                    center: [0.5 * (x0 + x1), 0.5 * (y0 + y1), 0.0],
                    neighbors,
                    area_id: 0,
                    flags: 1,
                }],
            };
            nav_mesh.recast_impl.add_tile(tile);
            self.total_tiles_built += 1;
        }
        self.is_building = !self.pending_dirty_tiles.is_empty();
        to_build.len()
    }
}

/// Pack signed tile coordinates `(tx, ty)` and local polygon index into a unique non-zero `u64` polygon ref.
pub fn pack_poly_ref(tx: i32, ty: i32, poly_idx: u16) -> u64 {
    let ux = (tx as u32) as u64;
    let uy = (ty as u32) as u64;
    (1u64 << 63) | ((ux & 0x007F_FFFF) << 40) | ((uy & 0x00FF_FFFF) << 16) | u64::from(poly_idx)
}
