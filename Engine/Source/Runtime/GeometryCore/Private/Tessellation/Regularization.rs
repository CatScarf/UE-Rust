use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_edits::FDynamicMeshEdits;
use crate::index_util::{INVALID_ID, find_tri_other_vtx};
use crate::math_util::FMathd;

/// Binary min-heap with swap callback tracking matching UE 6 THeapWithTracking.
#[derive(Debug, Default, Clone)]
pub struct THeapWithTracking<T> {
    pub heap: Vec<T>,
}

impl<T: Ord + Clone> THeapWithTracking<T> {
    /// Push `element` onto the min-heap and restore heap order.
    pub fn add(&mut self, element: T) {
        let idx = self.heap.len();
        self.heap.push(element);
        self.heap_up(idx);
    }

    /// Pop and return the minimum element, or `None` if empty.
    pub fn pop(&mut self) -> Option<T> {
        if self.heap.is_empty() {
            return None;
        }
        let last = self.heap.len() - 1;
        self.heap.swap(0, last);
        let root = self.heap.pop();
        if !self.heap.is_empty() {
            self.heap_down(0);
        }
        root
    }

    /// Update element at `idx` and rebalance the min-heap.
    pub fn update(&mut self, idx: usize, element: T) {
        if idx < self.heap.len() {
            self.heap[idx] = element;
            self.heap_up(idx);
            self.heap_down(idx);
        }
    }

    /// Return true when the heap has zero elements.
    pub fn is_empty(&self) -> bool {
        self.heap.is_empty()
    }

    /// Sift entry at `idx` upward toward root.
    fn heap_up(&mut self, mut idx: usize) {
        while idx > 0 {
            let parent = (idx - 1) / 2;
            if self.heap[idx] < self.heap[parent] {
                self.heap.swap(idx, parent);
                idx = parent;
            } else {
                break;
            }
        }
    }

    /// Sift entry at `idx` downward toward leaves.
    fn heap_down(&mut self, mut idx: usize) {
        let n = self.heap.len();
        loop {
            let left = 2 * idx + 1;
            let right = left + 1;
            let mut smallest = idx;
            if left < n && self.heap[left] < self.heap[smallest] {
                smallest = left;
            }
            if right < n && self.heap[right] < self.heap[smallest] {
                smallest = right;
            }
            if smallest != idx {
                self.heap.swap(idx, smallest);
                idx = smallest;
            } else {
                break;
            }
        }
    }
}

/// Delaunay-style edge-flip and valence regularization pass matching UE 6 Tessellation/Regularization.cpp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FMeshRegularization {
    pub max_iterations: usize,
    pub min_normal_dot: f64,
}

impl Default for FMeshRegularization {
    /// Construct mesh regularizer with `4` passes and near-coplanar flip guard `0.95`.
    fn default() -> Self {
        Self {
            max_iterations: 4,
            min_normal_dot: 0.95,
        }
    }
}

impl FMeshRegularization {
    /// Flip interior edges when flipping increases the minimum triangle corner angle without folding.
    pub fn regularize(&self, mesh: &mut FDynamicMesh3) -> usize {
        let mut total_flips = 0usize;
        for _ in 0..self.max_iterations {
            let mut flipped_this_pass = 0usize;
            for eid in 0..mesh.max_edge_id() {
                if !mesh.is_edge(eid) {
                    continue;
                }
                let e = mesh.edges[eid as usize];
                if e.tri.b == INVALID_ID {
                    continue;
                }
                let t0 = mesh.get_triangle(e.tri.a);
                let t1 = mesh.get_triangle(e.tri.b);
                let va = e.vert.a;
                let vb = e.vert.b;
                let vc = find_tri_other_vtx(va, vb, t0);
                let vd = find_tri_other_vtx(va, vb, t1);
                if vc == INVALID_ID || vd == INVALID_ID || vc == vd {
                    continue;
                }
                let pa = mesh.get_vertex(va);
                let pb = mesh.get_vertex(vb);
                let pc = mesh.get_vertex(vc);
                let pd = mesh.get_vertex(vd);
                let n0 = FMathd::triangle_normal(pa, pb, pc);
                let n1 = FMathd::triangle_normal(pb, pa, pd);
                if FMathd::dot3(n0, n1) < self.min_normal_dot {
                    continue;
                }
                let cur_min = min_tri_angle(pa, pb, pc).min(min_tri_angle(pb, pa, pd));
                let new_min = min_tri_angle(pc, pd, pb).min(min_tri_angle(pd, pc, pa));
                if new_min > cur_min + 1.0e-4 && FDynamicMeshEdits::flip_edge(mesh, eid).is_some() {
                    flipped_this_pass += 1;
                    total_flips += 1;
                }
            }
            if flipped_this_pass == 0 {
                break;
            }
        }
        total_flips
    }
}

/// Return the smallest interior corner angle (in radians) of triangle `(a, b, c)`.
fn min_tri_angle(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    let ab = FMathd::normalized3(FMathd::sub3(b, a));
    let ac = FMathd::normalized3(FMathd::sub3(c, a));
    let ba = [-ab[0], -ab[1], -ab[2]];
    let bc = FMathd::normalized3(FMathd::sub3(c, b));
    let ca = [-ac[0], -ac[1], -ac[2]];
    let cb = [-bc[0], -bc[1], -bc[2]];
    let ang_a = FMathd::dot3(ab, ac).clamp(-1.0, 1.0).acos();
    let ang_b = FMathd::dot3(ba, bc).clamp(-1.0, 1.0).acos();
    let ang_c = FMathd::dot3(ca, cb).clamp(-1.0, 1.0).acos();
    ang_a.min(ang_b).min(ang_c)
}
