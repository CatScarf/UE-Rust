use crate::nav_filters_navigation_query_filter::FNavigationQueryFilter;
use crate::nav_mesh_nav_mesh_path::FNavMeshPath;
use crate::navigation_path::FNavPathPoint;
use crate::navigation_system_types::FNavBox;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};
use ue_core::transform::FVector;

/// Single convex navigation polygon stored inside a tile matching Detour dtPoly.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRecastPoly {
    pub poly_ref: u64,
    pub vertices: Vec<FVector>,
    pub center: FVector,
    pub neighbors: Vec<u64>,
    pub area_id: u8,
    pub flags: u16,
}

/// Loaded navmesh tile containing convex polygons matching Detour dtMeshTile.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRecastNavMeshTile {
    pub tile_x: i32,
    pub tile_y: i32,
    pub tile_layer: i32,
    pub bounds: FNavBox,
    pub polys: Vec<FRecastPoly>,
}

/// Priority queue node for Detour-style A* polygon corridor search.
#[derive(Debug, Clone, Copy, PartialEq)]
struct FAStarPolyNode {
    f_score: f64,
    g_score: f64,
    poly_ref: u64,
}

impl Eq for FAStarPolyNode {}

impl Ord for FAStarPolyNode {
    /// Min-heap ordering by `f_score`, breaking ties by `poly_ref`.
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f_score
            .total_cmp(&self.f_score)
            .then_with(|| other.poly_ref.cmp(&self.poly_ref))
    }
}

impl PartialOrd for FAStarPolyNode {
    /// Delegate partial ordering to total ordering.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Detour navmesh runtime implementation backing ARecastNavMesh matching UE 6 FPImplRecastNavMesh.
#[derive(Debug, Default, Clone)]
pub struct FPImplRecastNavMesh {
    pub tiles: BTreeMap<(i32, i32, i32), FRecastNavMeshTile>,
    pub poly_lookup: BTreeMap<u64, ((i32, i32, i32), usize)>,
}

impl FPImplRecastNavMesh {
    /// Add or replace a navmesh tile and update the polygon reference lookup map.
    pub fn add_tile(&mut self, tile: FRecastNavMeshTile) {
        let key = (tile.tile_x, tile.tile_y, tile.tile_layer);
        self.remove_tile(tile.tile_x, tile.tile_y, tile.tile_layer);
        for (idx, poly) in tile.polys.iter().enumerate() {
            self.poly_lookup.insert(poly.poly_ref, (key, idx));
        }
        self.tiles.insert(key, tile);
    }

    /// Remove tile `(tile_x, tile_y, tile_layer)` and clear its polygon lookup entries.
    pub fn remove_tile(&mut self, tile_x: i32, tile_y: i32, tile_layer: i32) -> bool {
        let key = (tile_x, tile_y, tile_layer);
        let Some(old) = self.tiles.remove(&key) else {
            return false;
        };
        for poly in &old.polys {
            self.poly_lookup.remove(&poly.poly_ref);
        }
        true
    }

    /// Fetch polygon by `poly_ref`.
    pub fn get_poly(&self, poly_ref: u64) -> Option<&FRecastPoly> {
        let &(key, idx) = self.poly_lookup.get(&poly_ref)?;
        self.tiles.get(&key)?.polys.get(idx)
    }

    /// Find the nearest polygon passing `filter` within box `point +/- extent`.
    pub fn find_nearest_poly(
        &self,
        point: FVector,
        extent: FVector,
        filter: &FNavigationQueryFilter,
    ) -> Option<(u64, FVector)> {
        let query_box = FNavBox::new(
            [
                point[0] - extent[0],
                point[1] - extent[1],
                point[2] - extent[2],
            ],
            [
                point[0] + extent[0],
                point[1] + extent[1],
                point[2] + extent[2],
            ],
        );
        let mut best: Option<(u64, FVector, f64)> = None;
        for tile in self.tiles.values() {
            if tile.bounds.is_valid && !tile.bounds.intersects(&query_box) {
                continue;
            }
            for poly in &tile.polys {
                if !filter.pass_filter(poly.area_id, poly.flags) {
                    continue;
                }
                let dsq = dist_sq(point, poly.center);
                if best.is_none_or(|b| dsq < b.2) {
                    best = Some((poly.poly_ref, poly.center, dsq));
                }
            }
        }
        best.map(|(r, p, _)| (r, p))
    }

    /// Run A* across polygon adjacency from `start` to `end` respecting `filter` area costs and search node limit.
    pub fn find_path(
        &self,
        start: FVector,
        end: FVector,
        extent: FVector,
        filter: &FNavigationQueryFilter,
        cost_limit: f64,
    ) -> Option<FNavMeshPath> {
        let (start_ref, _) = self.find_nearest_poly(start, extent, filter)?;
        let (end_ref, _) = self.find_nearest_poly(end, extent, filter)?;

        let mut g_scores = BTreeMap::new();
        let mut parents = BTreeMap::new();
        let mut open = BinaryHeap::new();
        g_scores.insert(start_ref, 0.0f64);
        open.push(FAStarPolyNode {
            f_score: dist(start, end),
            g_score: 0.0,
            poly_ref: start_ref,
        });

        let mut best_ref = start_ref;
        let mut best_h = dist(start, end);
        let mut visited = 0u32;
        let mut reached_goal = false;

        while let Some(cur) = open.pop() {
            if cur.poly_ref == end_ref {
                reached_goal = true;
                best_ref = end_ref;
                break;
            }
            if visited >= filter.max_search_nodes {
                break;
            }
            if g_scores
                .get(&cur.poly_ref)
                .is_some_and(|&best| cur.g_score > best)
            {
                continue;
            }
            visited += 1;
            let Some(poly) = self.get_poly(cur.poly_ref) else {
                continue;
            };
            let h_cur = dist(poly.center, end);
            if h_cur < best_h {
                best_h = h_cur;
                best_ref = cur.poly_ref;
            }
            for &nbr_ref in &poly.neighbors {
                let Some(nbr) = self.get_poly(nbr_ref) else {
                    continue;
                };
                if !filter.pass_filter(nbr.area_id, nbr.flags) {
                    continue;
                }
                let step = dist(poly.center, nbr.center) as f32;
                let entering_new = nbr.area_id != poly.area_id;
                let step_cost =
                    f64::from(filter.get_traversal_cost(nbr.area_id, step, entering_new));
                let next_g = cur.g_score + step_cost;
                if next_g > cost_limit {
                    continue;
                }
                if g_scores.get(&nbr_ref).is_none_or(|&old| next_g < old) {
                    g_scores.insert(nbr_ref, next_g);
                    parents.insert(nbr_ref, cur.poly_ref);
                    open.push(FAStarPolyNode {
                        f_score: next_g + dist(nbr.center, end),
                        g_score: next_g,
                        poly_ref: nbr_ref,
                    });
                }
            }
        }

        let mut corridor = Vec::new();
        let mut walk = best_ref;
        corridor.push(walk);
        while let Some(&prev) = parents.get(&walk) {
            corridor.push(prev);
            walk = prev;
        }
        corridor.reverse();

        let mut out = FNavMeshPath {
            path_corridor: corridor.clone(),
            ..FNavMeshPath::default()
        };
        out.base.is_partial = !reached_goal;
        out.base.reached_search_limit = visited >= filter.max_search_nodes;
        out.base.path_points.push(FNavPathPoint::new(start));
        for &pref in &corridor {
            if let Some(p) = self.get_poly(pref) {
                let pt = FNavPathPoint {
                    node_ref: pref,
                    ..FNavPathPoint::new(p.center)
                };
                out.base.path_points.push(pt);
            }
        }
        if reached_goal {
            out.base.path_points.push(FNavPathPoint::new(end));
        }
        out.base.mark_ready();
        Some(out)
    }
}

/// Squared Euclidean distance between two 3D points.
fn dist_sq(a: FVector, b: FVector) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

/// Euclidean distance between two 3D points.
fn dist(a: FVector, b: FVector) -> f64 {
    dist_sq(a, b).sqrt()
}
