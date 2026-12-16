use crate::dynamic_mesh_attribute_set::FDynamicMeshAttributeSet;
use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_queries::FDynamicMeshQueries;
use crate::index_util::INVALID_ID;
use crate::math_util::FMathd;
use crate::split_attribute_welder::FSplitAttributeWelder;
use std::collections::{BTreeMap, BTreeSet};

/// Coincident boundary edge merger matching UE 6 FMergeCoincidentMeshEdges.
#[derive(Debug, Clone)]
pub struct FMergeCoincidentMeshEdges {
    pub merge_vertex_tolerance: f64,
    pub merge_search_tolerance: f64,
    pub only_unique_pairs: bool,
    pub weld_attrs_on_merged_edges: bool,
    pub split_attribute_welder: FSplitAttributeWelder,
    pub initial_num_boundary_edges: usize,
    pub final_num_boundary_edges: usize,
    pub merged_edge_count: usize,
}

impl Default for FMergeCoincidentMeshEdges {
    /// Construct merger with UE 6 default vertex tolerance (`1e-4`).
    fn default() -> Self {
        Self {
            merge_vertex_tolerance: 1e-4,
            merge_search_tolerance: 0.0,
            only_unique_pairs: false,
            weld_attrs_on_merged_edges: true,
            split_attribute_welder: FSplitAttributeWelder::default(),
            initial_num_boundary_edges: 0,
            final_num_boundary_edges: 0,
            merged_edge_count: 0,
        }
    }
}

impl FMergeCoincidentMeshEdges {
    /// Find and weld coincident boundary edges in `mesh` (optionally restricted to `edges_to_merge`).
    pub fn apply(
        &mut self,
        mesh: &mut FDynamicMesh3,
        mut attributes: Option<&mut FDynamicMeshAttributeSet>,
        edges_to_merge: Option<&BTreeSet<i32>>,
    ) -> bool {
        let merge_dist_sq = self.merge_vertex_tolerance * self.merge_vertex_tolerance;
        let search_tol = if self.merge_search_tolerance > 0.0 {
            self.merge_search_tolerance
        } else {
            2.0 * self.merge_vertex_tolerance
        };
        let search_tol_sq = search_tol * search_tol;

        let mut boundary_edges = Vec::new();
        let mut midpoints = Vec::new();
        for eid in 0..mesh.max_edge_id() {
            if FDynamicMeshQueries::is_boundary_edge(mesh, eid) {
                let e = mesh.edges[eid as usize];
                let mid = FMathd::lerp3(mesh.get_vertex(e.vert.a), mesh.get_vertex(e.vert.b), 0.5);
                boundary_edges.push(eid);
                midpoints.push(mid);
            }
        }
        self.initial_num_boundary_edges = boundary_edges.len();
        self.merged_edge_count = 0;

        let bounds = FDynamicMeshQueries::get_bounds(mesh);
        let hash_n = if self.initial_num_boundary_edges > 100_000 {
            512.0
        } else if self.initial_num_boundary_edges > 10_000 {
            256.0
        } else if self.initial_num_boundary_edges > 1_000 {
            128.0
        } else {
            64.0
        };
        let max_dim = (bounds.max[0] - bounds.min[0])
            .max(bounds.max[1] - bounds.min[1])
            .max(bounds.max[2] - bounds.min[2])
            .max(0.0);
        let cell_size = (max_dim / hash_n).max(search_tol.max(FMathd::ZERO_TOLERANCE));
        let mut grid: BTreeMap<(i64, i64, i64), Vec<usize>> = BTreeMap::new();
        let mut equiv: BTreeMap<i32, Vec<i32>> = BTreeMap::new();

        for (idx, &eid) in boundary_edges.iter().enumerate() {
            let mid = midpoints[idx];
            let cell = quantize_cell(mid, cell_size);
            let e = mesh.edges[eid as usize];
            let a = mesh.get_vertex(e.vert.a);
            let b = mesh.get_vertex(e.vert.b);

            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(bucket) = grid.get(&(cell.0 + dx, cell.1 + dy, cell.2 + dz))
                        else {
                            continue;
                        };
                        for &prev_idx in bucket {
                            let d = FMathd::sub3(mid, midpoints[prev_idx]);
                            if FMathd::dot3(d, d) > search_tol_sq {
                                continue;
                            }
                            let other_eid = boundary_edges[prev_idx];
                            let oe = mesh.edges[other_eid as usize];
                            let c = mesh.get_vertex(oe.vert.a);
                            let dd = mesh.get_vertex(oe.vert.b);
                            if is_same_edge(a, b, c, dd, merge_dist_sq) {
                                equiv.entry(eid).or_default().push(other_eid);
                                equiv.entry(other_eid).or_default().push(eid);
                            }
                        }
                    }
                }
            }
            grid.entry(cell).or_default().push(idx);
        }

        let mut order: Vec<(usize, i32)> = equiv
            .iter()
            .filter_map(|(&eid, list)| {
                if self.only_unique_pairs {
                    if list.len() != 1 {
                        return None;
                    }
                    let other = list[0];
                    let rev = equiv.get(&other)?;
                    if rev.len() != 1 || rev[0] != eid {
                        return None;
                    }
                }
                Some((list.len(), eid))
            })
            .collect();
        order.sort_by_key(|&(count, eid)| (count, eid));

        let mut processed = BTreeSet::new();
        for (_, eid) in order {
            if !processed.insert(eid) || !FDynamicMeshQueries::is_boundary_edge(mesh, eid) {
                continue;
            }
            let Some(matches) = equiv.get(&eid) else {
                continue;
            };
            for &other_eid in matches {
                if processed.contains(&other_eid)
                    || !FDynamicMeshQueries::is_boundary_edge(mesh, other_eid)
                {
                    continue;
                }
                let allowed =
                    edges_to_merge.is_none_or(|set| set.contains(&eid) || set.contains(&other_eid));
                if !allowed {
                    continue;
                }
                if let Some((kept_a, kept_b)) =
                    weld_boundary_edge_pair(mesh, eid, other_eid, merge_dist_sq)
                {
                    processed.insert(other_eid);
                    self.merged_edge_count += 1;
                    if self.weld_attrs_on_merged_edges
                        && let Some(attrs) = attributes.as_deref_mut()
                    {
                        self.split_attribute_welder
                            .weld_split_elements(mesh, attrs, kept_a);
                        self.split_attribute_welder
                            .weld_split_elements(mesh, attrs, kept_b);
                    }
                    break;
                }
            }
        }

        self.final_num_boundary_edges = (0..mesh.max_edge_id())
            .filter(|&eid| FDynamicMeshQueries::is_boundary_edge(mesh, eid))
            .count();
        true
    }
}

/// Test whether two unordered segments `(a, b)` and `(c, d)` match within squared vertex tolerance.
fn is_same_edge(a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3], tol_sq: f64) -> bool {
    let dist_sq = |u: [f64; 3], v: [f64; 3]| {
        let diff = FMathd::sub3(u, v);
        FMathd::dot3(diff, diff)
    };
    (dist_sq(a, c) <= tol_sq && dist_sq(b, d) <= tol_sq)
        || (dist_sq(a, d) <= tol_sq && dist_sq(b, c) <= tol_sq)
}

/// Quantize a 3D point into integer grid coordinates.
fn quantize_cell(p: [f64; 3], cell_size: f64) -> (i64, i64, i64) {
    (
        (p[0] / cell_size).floor() as i64,
        (p[1] / cell_size).floor() as i64,
        (p[2] / cell_size).floor() as i64,
    )
}

/// Weld two coincident boundary edges by snapping and replacing the redundant endpoints in incident triangles.
fn weld_boundary_edge_pair(
    mesh: &mut FDynamicMesh3,
    keep_eid: i32,
    remove_eid: i32,
    tol_sq: f64,
) -> Option<(i32, i32)> {
    let ke = mesh.edges[keep_eid as usize];
    let re = mesh.edges[remove_eid as usize];
    if ke.tri.a == re.tri.a || ke.tri.b != INVALID_ID || re.tri.b != INVALID_ID {
        return None;
    }
    let pa = mesh.get_vertex(ke.vert.a);
    let pb = mesh.get_vertex(ke.vert.b);
    let pc = mesh.get_vertex(re.vert.a);
    let pd = mesh.get_vertex(re.vert.b);
    let dist_sq = |u: [f64; 3], v: [f64; 3]| {
        let diff = FMathd::sub3(u, v);
        FMathd::dot3(diff, diff)
    };
    let (map_a, map_b) = if dist_sq(pa, pc) <= tol_sq && dist_sq(pb, pd) <= tol_sq {
        ((re.vert.a, ke.vert.a), (re.vert.b, ke.vert.b))
    } else if dist_sq(pa, pd) <= tol_sq && dist_sq(pb, pc) <= tol_sq {
        ((re.vert.b, ke.vert.a), (re.vert.a, ke.vert.b))
    } else {
        return None;
    };
    let affected_tris: BTreeSet<i32> = [map_a.0, map_b.0]
        .into_iter()
        .filter(|&v| v != map_a.1 && v != map_b.1)
        .flat_map(|v| FDynamicMeshQueries::get_vtx_triangles(mesh, v))
        .collect();
    let mut saved = Vec::new();
    for tid in affected_tris {
        let mut tri = mesh.get_triangle(tid);
        let gid = mesh
            .triangle_groups
            .as_ref()
            .and_then(|g| g.get(tid as usize).copied())
            .unwrap_or(0);
        for c in 0..3 {
            let v = tri.get(c);
            let mapped = if v == map_a.0 {
                map_a.1
            } else if v == map_b.0 {
                map_b.1
            } else {
                continue;
            };
            match c {
                0 => tri.a = mapped,
                1 => tri.b = mapped,
                _ => tri.c = mapped,
            }
        }
        if tri.a == tri.b || tri.b == tri.c || tri.c == tri.a {
            return None;
        }
        saved.push((tid, tri, gid));
    }
    for &(tid, _, _) in &saved {
        mesh.remove_triangle(tid, true);
    }
    for &(_, tri, gid) in &saved {
        mesh.append_triangle(tri, gid);
    }
    Some((ke.vert.a, ke.vert.b))
}
