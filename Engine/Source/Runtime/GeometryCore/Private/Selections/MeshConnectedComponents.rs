use crate::dynamic_mesh3::FDynamicMesh3;
use crate::index_util::INVALID_ID;
use std::collections::VecDeque;

/// Single connected component (triangles or vertices) matching UE 6 FMeshConnectedComponents::FComponent.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMeshComponent {
    pub indices: Vec<i32>,
}

/// Connected-component flood-fill finder over triangles and vertices matching UE 6 FMeshConnectedComponents.
#[derive(Debug, Default, Clone)]
pub struct FMeshConnectedComponents {
    pub components: Vec<FMeshComponent>,
}

impl FMeshConnectedComponents {
    /// Return the number of discovered connected components.
    pub fn num(&self) -> usize {
        self.components.len()
    }

    /// Find all edge-connected triangle components across `mesh`.
    pub fn find_connected_triangles<F>(&mut self, mesh: &FDynamicMesh3, mut predicate: F)
    where
        F: FnMut(i32, i32) -> bool,
    {
        self.components.clear();
        let max_t = mesh.max_triangle_id().max(0) as usize;
        let mut state = vec![0u8; max_t];
        for tid in 0..max_t {
            if mesh.triangle_valid[tid] {
                state[tid] = 1;
            }
        }
        self.flood_triangles(mesh, &mut state, &mut predicate);
    }

    /// Find edge-connected triangle components restricted to `triangle_roi`.
    pub fn find_connected_triangles_in_roi<F>(
        &mut self,
        mesh: &FDynamicMesh3,
        triangle_roi: &[i32],
        mut predicate: F,
    ) where
        F: FnMut(i32, i32) -> bool,
    {
        self.components.clear();
        let max_t = mesh.max_triangle_id().max(0) as usize;
        let mut state = vec![0u8; max_t];
        for &tid in triangle_roi {
            if mesh.is_triangle(tid) {
                state[tid as usize] = 1;
            }
        }
        self.flood_triangles(mesh, &mut state, &mut predicate);
    }

    /// Find connected triangle components reachable from `seed_triangles`.
    pub fn find_triangles_connected_to_seeds<F>(
        &mut self,
        mesh: &FDynamicMesh3,
        seed_triangles: &[i32],
        mut predicate: F,
    ) where
        F: FnMut(i32, i32) -> bool,
    {
        self.components.clear();
        let max_t = mesh.max_triangle_id().max(0) as usize;
        let mut state = vec![0u8; max_t];
        for tid in 0..max_t {
            if mesh.triangle_valid[tid] {
                state[tid] = 1;
            }
        }
        for &seed in seed_triangles {
            if mesh.is_triangle(seed) && state[seed as usize] == 1 {
                let comp = bfs_triangle_component(mesh, seed, &mut state, &mut predicate);
                self.components.push(FMeshComponent { indices: comp });
            }
        }
    }

    /// Find all edge-connected vertex components across `mesh`.
    pub fn find_connected_vertices<F>(&mut self, mesh: &FDynamicMesh3, mut predicate: F)
    where
        F: FnMut(i32, i32) -> bool,
    {
        self.components.clear();
        let max_v = mesh.max_vertex_id().max(0) as usize;
        let mut state = vec![0u8; max_v];
        for vid in 0..max_v {
            if mesh.vertex_valid[vid] {
                state[vid] = 1;
            }
        }
        for start_v in 0..max_v {
            if state[start_v] != 1 {
                continue;
            }
            let mut queue = VecDeque::new();
            let mut indices = Vec::new();
            state[start_v] = 2;
            queue.push_back(start_v as i32);
            while let Some(vid) = queue.pop_front() {
                indices.push(vid);
                for eid in mesh.vertex_edge_lists.values(vid as usize) {
                    if !mesh.is_edge(eid) {
                        continue;
                    }
                    let ev = mesh.edges[eid as usize].vert;
                    let other = if ev.a == vid { ev.b } else { ev.a };
                    if other >= 0 && state[other as usize] == 1 && predicate(vid, other) {
                        state[other as usize] = 2;
                        queue.push_back(other);
                    }
                }
            }
            self.components.push(FMeshComponent { indices });
        }
    }

    /// Return the index of the component with the largest element count, or `-1`.
    pub fn get_largest_index_by_count(&self) -> i32 {
        self.components
            .iter()
            .enumerate()
            .max_by_key(|(_, c)| c.indices.len())
            .map_or(-1, |(i, _)| i as i32)
    }

    /// Sort components in descending order of element count.
    pub fn sort_by_count(&mut self, largest_first: bool) {
        if largest_first {
            self.components
                .sort_by_key(|a| std::cmp::Reverse(a.indices.len()));
        } else {
            self.components.sort_by_key(|c| c.indices.len());
        }
    }

    /// Run BFS across all unprocessed triangles in `state`.
    fn flood_triangles<F>(&mut self, mesh: &FDynamicMesh3, state: &mut [u8], predicate: &mut F)
    where
        F: FnMut(i32, i32) -> bool,
    {
        for start in 0..state.len() {
            if state[start] == 1 {
                let comp = bfs_triangle_component(mesh, start as i32, state, predicate);
                self.components.push(FMeshComponent { indices: comp });
            }
        }
    }
}

/// Flood-fill a single triangle component starting from `seed`.
fn bfs_triangle_component<F>(
    mesh: &FDynamicMesh3,
    seed: i32,
    state: &mut [u8],
    predicate: &mut F,
) -> Vec<i32>
where
    F: FnMut(i32, i32) -> bool,
{
    let mut queue = VecDeque::new();
    let mut indices = Vec::new();
    state[seed as usize] = 2;
    queue.push_back(seed);
    while let Some(tid) = queue.pop_front() {
        indices.push(tid);
        let te = mesh.get_tri_edges(tid);
        for c in 0..3 {
            let eid = te.get(c);
            if !mesh.is_edge(eid) {
                continue;
            }
            let et = mesh.edges[eid as usize].tri;
            let other = if et.a == tid { et.b } else { et.a };
            if other != INVALID_ID && state[other as usize] == 1 && predicate(tid, other) {
                state[other as usize] = 2;
                queue.push_back(other);
            }
        }
    }
    indices
}
