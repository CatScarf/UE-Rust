use crate::dynamic_mesh3::FDynamicMesh3;
use crate::edge_loop::FEdgeLoop;
use crate::index_util::INVALID_ID;
use std::collections::BTreeSet;

/// Boundary loop extractor for an arbitrary triangle subset matching UE 6 FMeshRegionBoundaryLoops.
#[derive(Debug, Default, Clone)]
pub struct FMeshRegionBoundaryLoops {
    pub loops: Vec<FEdgeLoop>,
    pub region_triangles: BTreeSet<i32>,
    pub failed: bool,
}

impl FMeshRegionBoundaryLoops {
    /// Extract all oriented closed boundary loops enclosing `triangles` on `mesh`.
    pub fn compute(&mut self, mesh: &FDynamicMesh3, triangles: &[i32]) -> bool {
        self.loops.clear();
        self.region_triangles.clear();
        self.failed = false;
        for &tid in triangles {
            if mesh.is_triangle(tid) {
                self.region_triangles.insert(tid);
            }
        }
        if self.region_triangles.is_empty() {
            return true;
        }

        let mut directed_edges: Vec<(i32, i32, i32)> = Vec::new();
        for &tid in &self.region_triangles {
            let tri = mesh.get_triangle(tid);
            let te = mesh.get_tri_edges(tid);
            let pairs = [
                (tri.a, tri.b, te.a),
                (tri.b, tri.c, te.b),
                (tri.c, tri.a, te.c),
            ];
            for (va, vb, eid) in pairs {
                if !mesh.is_edge(eid) {
                    continue;
                }
                let et = mesh.edges[eid as usize].tri;
                let other = if et.a == tid { et.b } else { et.a };
                if other == INVALID_ID || !self.region_triangles.contains(&other) {
                    directed_edges.push((va, vb, eid));
                }
            }
        }

        let mut used = vec![false; directed_edges.len()];
        for start in 0..directed_edges.len() {
            if used[start] {
                continue;
            }
            used[start] = true;
            let (start_v, mut cur_v, first_eid) = directed_edges[start];
            let mut verts = vec![start_v];
            let mut edges = vec![first_eid];
            let mut closed = false;
            loop {
                if cur_v == start_v {
                    closed = true;
                    break;
                }
                let next_idx =
                    (0..directed_edges.len()).find(|&i| !used[i] && directed_edges[i].0 == cur_v);
                let Some(idx) = next_idx else {
                    self.failed = true;
                    break;
                };
                used[idx] = true;
                verts.push(cur_v);
                edges.push(directed_edges[idx].2);
                cur_v = directed_edges[idx].1;
            }
            if closed {
                self.loops.push(FEdgeLoop::initialize(verts, edges, None));
            }
        }
        !self.failed
    }

    /// Return the index of the region boundary loop with the most vertices, or `-1`.
    pub fn get_max_vertices_loop_index(&self) -> i32 {
        self.loops
            .iter()
            .enumerate()
            .max_by_key(|(_, lp)| lp.vertices.len())
            .map_or(-1, |(i, _)| i as i32)
    }

    /// Return true when `eid` lies on the boundary of `region_triangles`.
    pub fn is_region_boundary_edge(&self, mesh: &FDynamicMesh3, eid: i32) -> bool {
        if !mesh.is_edge(eid) {
            return false;
        }
        let et = mesh.edges[eid as usize].tri;
        let in_a = et.a != INVALID_ID && self.region_triangles.contains(&et.a);
        let in_b = et.b != INVALID_ID && self.region_triangles.contains(&et.b);
        in_a ^ in_b
    }
}
