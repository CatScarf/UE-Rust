//! Detour navmesh runtime query, A* corridor search, portal extraction, Simple Stupid Funnel string-pulling, and navmesh raycast matching UE 6 `FPImplRecastNavMesh`.

use crate::nav_filters_navigation_query_filter::FNavigationQueryFilter;
use crate::nav_mesh_nav_mesh_path::{FNavMeshPath, FNavigationPortalEdge};
use crate::navigation_path::FNavPathPoint;
use crate::navigation_system_types::FNavBox;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};
use ue_core::transform::FVector;

const PORTAL_EPS_SQ: f64 = 1e-4;

/// Single convex navigation polygon stored inside a tile matching Detour `dtPoly`.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRecastPoly {
    pub poly_ref: u64,
    pub vertices: Vec<FVector>,
    pub center: FVector,
    pub neighbors: Vec<u64>,
    pub area_id: u8,
    pub flags: u16,
}

/// Loaded navmesh tile containing convex polygons matching Detour `dtMeshTile`.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRecastNavMeshTile {
    pub tile_x: i32,
    pub tile_y: i32,
    pub tile_layer: i32,
    pub bounds: FNavBox,
    pub polys: Vec<FRecastPoly>,
}

/// Result of a 2D polygon-mesh raycast matching Detour `dtNavMeshQuery::raycast`.
#[derive(Debug, Clone, PartialEq)]
pub struct FRecastRaycastHit {
    pub t: f64,
    pub hit_normal: FVector,
    pub hit_point: FVector,
    pub visited_polys: Vec<u64>,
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

/// Detour navmesh runtime implementation backing `ARecastNavMesh` matching UE 6 `FPImplRecastNavMesh`.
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

    /// Extract the oriented `(left, right)` shared portal segment between adjacent polygons `from_ref` and `to_ref`.
    pub fn get_portal_points(&self, from_ref: u64, to_ref: u64) -> Option<(FVector, FVector)> {
        let from_poly = self.get_poly(from_ref)?;
        let to_poly = self.get_poly(to_ref)?;
        let n = from_poly.vertices.len();
        if n < 2 || to_poly.vertices.len() < 2 {
            return None;
        }
        for i in 0..n {
            let a = from_poly.vertices[i];
            let b = from_poly.vertices[(i + 1) % n];
            let has_a = to_poly
                .vertices
                .iter()
                .any(|&v| dist_sq_2d(v, a) <= PORTAL_EPS_SQ);
            let has_b = to_poly
                .vertices
                .iter()
                .any(|&v| dist_sq_2d(v, b) <= PORTAL_EPS_SQ);
            if has_a && has_b {
                // Orient portal so `left` is to the left of the direction `from.center -> to.center` in XY.
                let dir_x = to_poly.center[0] - from_poly.center[0];
                let dir_y = to_poly.center[1] - from_poly.center[1];
                let cross_a =
                    dir_x * (a[1] - from_poly.center[1]) - dir_y * (a[0] - from_poly.center[0]);
                let cross_b =
                    dir_x * (b[1] - from_poly.center[1]) - dir_y * (b[0] - from_poly.center[0]);
                return if cross_a >= cross_b {
                    Some((a, b))
                } else {
                    Some((b, a))
                };
            }
        }
        // Fallback midpoint portal when adjacent tiles touch without coincident vertices.
        let mid = [
            0.5 * (from_poly.center[0] + to_poly.center[0]),
            0.5 * (from_poly.center[1] + to_poly.center[1]),
            0.5 * (from_poly.center[2] + to_poly.center[2]),
        ];
        Some((mid, mid))
    }

    /// Run Detour's Simple Stupid Funnel Algorithm to string-pull a taut shortest path through portal edges.
    pub fn find_straight_path(
        &self,
        start: FVector,
        end: FVector,
        corridor: &[u64],
    ) -> (Vec<FVector>, Vec<FNavigationPortalEdge>) {
        let mut portals = Vec::new();
        for pair in corridor.windows(2) {
            if let Some((left, right)) = self.get_portal_points(pair[0], pair[1]) {
                portals.push(FNavigationPortalEdge {
                    left,
                    right,
                    to_node: pair[1],
                });
            }
        }

        let mut funnel_portals: Vec<(FVector, FVector)> = Vec::with_capacity(portals.len() + 2);
        funnel_portals.push((start, start));
        for edge in &portals {
            funnel_portals.push((edge.left, edge.right));
        }
        funnel_portals.push((end, end));

        let mut straight = vec![start];
        let mut portal_apex = start;
        let mut portal_left = start;
        let mut portal_right = start;
        let mut left_index = 0usize;
        let mut right_index = 0usize;

        let mut i = 1usize;
        while i < funnel_portals.len() {
            let (left, right) = funnel_portals[i];

            // Tighten right side of funnel.
            if tri_area_2d(portal_apex, portal_right, right) >= 0.0 {
                if eq_2d(portal_apex, portal_right)
                    || tri_area_2d(portal_apex, portal_left, right) < 0.0
                {
                    portal_right = right;
                    right_index = i;
                } else {
                    // Right crossed over left -> emit left corner as new apex.
                    if !eq_2d(*straight.last().unwrap_or(&start), portal_left) {
                        straight.push(portal_left);
                    }
                    portal_apex = portal_left;
                    let apex_index = left_index;
                    portal_left = portal_apex;
                    portal_right = portal_apex;
                    left_index = apex_index;
                    right_index = apex_index;
                    i = apex_index + 1;
                    continue;
                }
            }

            // Tighten left side of funnel.
            if tri_area_2d(portal_apex, portal_left, left) <= 0.0 {
                if eq_2d(portal_apex, portal_left)
                    || tri_area_2d(portal_apex, portal_right, left) > 0.0
                {
                    portal_left = left;
                    left_index = i;
                } else {
                    // Left crossed over right -> emit right corner as new apex.
                    if !eq_2d(*straight.last().unwrap_or(&start), portal_right) {
                        straight.push(portal_right);
                    }
                    portal_apex = portal_right;
                    let apex_index = right_index;
                    portal_left = portal_apex;
                    portal_right = portal_apex;
                    left_index = apex_index;
                    right_index = apex_index;
                    i = apex_index + 1;
                    continue;
                }
            }
            i += 1;
        }

        if !eq_2d(*straight.last().unwrap_or(&start), end) {
            straight.push(end);
        }
        (straight, portals)
    }

    /// Run A* across polygon adjacency from `start` to `end` and string-pull via Detour funnel.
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
        let mut node_pos: BTreeMap<u64, FVector> = BTreeMap::new();
        let mut parents = BTreeMap::new();
        let mut open = BinaryHeap::new();
        g_scores.insert(start_ref, 0.0f64);
        node_pos.insert(start_ref, start);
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
            let cur_pos = node_pos.get(&cur.poly_ref).copied().unwrap_or(poly.center);
            let h_cur = dist(cur_pos, end);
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
                let next_pos = if nbr_ref == end_ref {
                    end
                } else if let Some((pl, pr)) = self.get_portal_points(cur.poly_ref, nbr_ref) {
                    [
                        0.5 * (pl[0] + pr[0]),
                        0.5 * (pl[1] + pr[1]),
                        0.5 * (pl[2] + pr[2]),
                    ]
                } else {
                    nbr.center
                };
                let step = dist(cur_pos, next_pos) as f32;
                let entering_new = nbr.area_id != poly.area_id;
                let step_cost =
                    f64::from(filter.get_traversal_cost(nbr.area_id, step, entering_new));
                let next_g = cur.g_score + step_cost;
                if next_g > cost_limit {
                    continue;
                }
                if g_scores.get(&nbr_ref).is_none_or(|&old| next_g < old) {
                    g_scores.insert(nbr_ref, next_g);
                    node_pos.insert(nbr_ref, next_pos);
                    parents.insert(nbr_ref, cur.poly_ref);
                    open.push(FAStarPolyNode {
                        f_score: next_g + dist(next_pos, end),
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

        let goal_pt = if reached_goal {
            end
        } else {
            self.get_poly(best_ref).map(|p| p.center).unwrap_or(end)
        };
        let (straight_pts, portals) = self.find_straight_path(start, goal_pt, &corridor);

        let mut out = FNavMeshPath {
            path_corridor: corridor,
            path_corridor_edges: portals,
            corridor_edges_generated: true,
            is_string_pulled: true,
            ..FNavMeshPath::default()
        };
        out.base.is_partial = !reached_goal;
        out.base.reached_search_limit = visited >= filter.max_search_nodes;
        for pt in straight_pts {
            out.base.path_points.push(FNavPathPoint::new(pt));
        }
        out.base.mark_ready();
        Some(out)
    }

    /// Walk a 2D ray from `start` toward `end` across connected navmesh polygons until wall hit or goal.
    pub fn raycast_navmesh(
        &self,
        start: FVector,
        end: FVector,
        extent: FVector,
        filter: &FNavigationQueryFilter,
    ) -> Option<FRecastRaycastHit> {
        let (mut cur_ref, _) = self.find_nearest_poly(start, extent, filter)?;
        let mut visited = vec![cur_ref];
        let mut best_t = 1.0f64;
        let mut hit_normal = [0.0; 3];

        for _ in 0..256 {
            let poly = self.get_poly(cur_ref)?;
            let n = poly.vertices.len();
            let mut exit_edge: Option<(usize, f64, FVector)> = None;
            for i in 0..n {
                let va = poly.vertices[i];
                let vb = poly.vertices[(i + 1) % n];
                if let Some((t_ray, normal)) = ray_exit_edge_2d(start, end, va, vb)
                    && exit_edge.is_none_or(|(_, best, _)| t_ray < best)
                {
                    exit_edge = Some((i, t_ray, normal));
                }
            }
            let Some((edge_idx, t_exit, normal)) = exit_edge else {
                break;
            };
            if t_exit >= 1.0 {
                break;
            }
            let va = poly.vertices[edge_idx];
            let vb = poly.vertices[(edge_idx + 1) % n];
            let next_poly = poly.neighbors.iter().copied().find(|&nref| {
                !visited.contains(&nref)
                    && self.get_poly(nref).is_some_and(|np| {
                        filter.pass_filter(np.area_id, np.flags)
                            && np
                                .vertices
                                .iter()
                                .any(|&v| dist_sq_2d(v, va) <= PORTAL_EPS_SQ)
                            && np
                                .vertices
                                .iter()
                                .any(|&v| dist_sq_2d(v, vb) <= PORTAL_EPS_SQ)
                    })
            });
            if let Some(nref) = next_poly {
                visited.push(nref);
                cur_ref = nref;
            } else {
                best_t = t_exit.clamp(0.0, 1.0);
                hit_normal = normal;
                break;
            }
        }
        let hit_point = [
            start[0] + (end[0] - start[0]) * best_t,
            start[1] + (end[1] - start[1]) * best_t,
            start[2] + (end[2] - start[2]) * best_t,
        ];
        Some(FRecastRaycastHit {
            t: best_t,
            hit_normal,
            hit_point,
            visited_polys: visited,
        })
    }
}

/// Signed 2D triangle area `2 * Area(a, b, c)` in the XY plane for funnel winding tests.
fn tri_area_2d(a: FVector, b: FVector, c: FVector) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Test whether two 3D points coincide in XY within funnel tolerance.
fn eq_2d(a: FVector, b: FVector) -> bool {
    dist_sq_2d(a, b) <= 1e-8
}

/// Squared 2D XY distance between two 3D points.
fn dist_sq_2d(a: FVector, b: FVector) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    dx * dx + dy * dy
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

/// Compute exit parameter `t in [0, 1]` where ray `start -> end` crosses CCW polygon edge `va -> vb`.
fn ray_exit_edge_2d(
    start: FVector,
    end: FVector,
    va: FVector,
    vb: FVector,
) -> Option<(f64, FVector)> {
    let rx = end[0] - start[0];
    let ry = end[1] - start[1];
    let ex = vb[0] - va[0];
    let ey = vb[1] - va[1];
    // Outward normal for CCW polygon edge is `(ey, -ex)`.
    let nx = ey;
    let ny = -ex;
    if rx * nx + ry * ny <= 1e-9 {
        return None;
    }
    let denom = rx * ey - ry * ex;
    if denom.abs() <= 1e-10 {
        return None;
    }
    let dx = va[0] - start[0];
    let dy = va[1] - start[1];
    let t = (dx * ey - dy * ex) / denom;
    let s = (dx * ry - dy * rx) / denom;
    if (0.0..=1.0).contains(&t) && (-1e-4..=1.0 + 1e-4).contains(&s) {
        let len = nx.hypot(ny).max(1e-10);
        Some((t, [nx / len, ny / len, 0.0]))
    } else {
        None
    }
}
