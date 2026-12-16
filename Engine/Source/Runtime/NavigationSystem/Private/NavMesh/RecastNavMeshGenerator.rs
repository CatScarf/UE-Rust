use crate::nav_mesh_p_impl_recast_nav_mesh::{FRecastNavMeshTile, FRecastPoly};
use crate::nav_mesh_recast_nav_mesh::ARecastNavMesh;
use crate::navigation_dirty_areas_controller::FNavigationDirtyArea;
use crate::navigation_system_types::FNavBox;
use std::collections::BTreeSet;

/// Pending tile build coordinate matching UE 6 FRecastNavMeshGenerator::FPendingTileElement.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FPendingTileElement {
    pub tile_x: i32,
    pub tile_y: i32,
    pub dirty_flags: u8,
}

/// Async tile generator building Recast navmesh tiles over dirty world regions matching UE 6 FRecastNavMeshGenerator.
#[derive(Debug, Default, Clone)]
pub struct FRecastNavMeshGenerator {
    pub pending_dirty_tiles: BTreeSet<FPendingTileElement>,
    pub total_tiles_built: usize,
    pub max_tile_generator_tasks: usize,
    pub is_building: bool,
}

impl FRecastNavMeshGenerator {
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

    /// Process up to `max_tiles_this_tick` pending tiles and emit single-quad walkable tiles into `nav_mesh`.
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
    ((ux & 0x00FF_FFFF) << 40) | ((uy & 0x00FF_FFFF) << 16) | u64::from(poly_idx) | 1
}
