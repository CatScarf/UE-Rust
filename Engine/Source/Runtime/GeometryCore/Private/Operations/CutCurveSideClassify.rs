use crate::dynamic_mesh3::FDynamicMesh3;
use crate::index_util::INVALID_ID;
use crate::math_util::FMathd;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};

/// Priority-queue node for shortest-path gap bridging along mesh edges.
#[derive(Debug, Clone, Copy, PartialEq)]
struct FDijkstraEntry {
    cost: f64,
    vid: i32,
}

impl Eq for FDijkstraEntry {}

impl Ord for FDijkstraEntry {
    /// Min-heap ordering by path cost then vertex ID.
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| other.vid.cmp(&self.vid))
    }
}

impl PartialOrd for FDijkstraEntry {
    /// Delegate partial ordering to total ordering.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Bridge a gap between two mesh vertices along existing edges penalizing deviation from the chord matching UE 6 CutCurveSideClassify::BridgeGap.
pub fn bridge_gap(
    mesh: &FDynamicMesh3,
    from_vid: i32,
    to_vid: i32,
    expected_path_length: f64,
    max_path_length_factor: f64,
    barrier_edges: &mut BTreeSet<i32>,
) -> bool {
    if !mesh.is_vertex(from_vid) || !mesh.is_vertex(to_vid) {
        return false;
    }
    if from_vid == to_vid {
        return true;
    }
    let from_pos = mesh.get_vertex(from_vid);
    let to_pos = mesh.get_vertex(to_vid);
    let expected = expected_path_length.max(FMathd::ZERO_TOLERANCE);
    let max_cost = expected * max_path_length_factor.max(1.0);

    let mut dist: BTreeMap<i32, f64> = BTreeMap::new();
    let mut parent: BTreeMap<i32, i32> = BTreeMap::new();
    let mut heap = BinaryHeap::new();
    dist.insert(from_vid, 0.0);
    heap.push(FDijkstraEntry {
        cost: 0.0,
        vid: from_vid,
    });

    let mut found = false;
    while let Some(FDijkstraEntry { cost, vid }) = heap.pop() {
        if cost > max_cost {
            break;
        }
        if dist.get(&vid).is_some_and(|&best| cost > best) {
            continue;
        }
        if vid == to_vid {
            found = true;
            break;
        }
        let pos = mesh.get_vertex(vid);
        for eid in mesh.vertex_edge_lists.values(vid as usize) {
            if !mesh.is_edge(eid) {
                continue;
            }
            let ev = mesh.edges[eid as usize].vert;
            let next_v = if ev.a == vid { ev.b } else { ev.a };
            let next_pos = mesh.get_vertex(next_v);
            let step = FMathd::sub3(next_pos, pos);
            let step_len = FMathd::dot3(step, step).sqrt();
            let dev = point_segment_dist(next_pos, from_pos, to_pos);
            let next_cost = cost + step_len * (1.0 + dev / expected);
            if next_cost <= max_cost && dist.get(&next_v).is_none_or(|&best| next_cost < best) {
                dist.insert(next_v, next_cost);
                parent.insert(next_v, vid);
                heap.push(FDijkstraEntry {
                    cost: next_cost,
                    vid: next_v,
                });
            }
        }
    }
    if !found {
        return false;
    }
    let mut walk = to_vid;
    while walk != from_vid {
        let Some(&prev) = parent.get(&walk) else {
            return false;
        };
        let eid = mesh.find_edge(prev, walk);
        if eid != INVALID_ID {
            barrier_edges.insert(eid);
        }
        walk = prev;
    }
    true
}

/// Partition mesh triangles into two sides separated by `barrier_edges` using flood-fill from seed triangles.
pub fn classify_triangles_across_cut(
    mesh: &FDynamicMesh3,
    barrier_edges: &BTreeSet<i32>,
    seed_positive: &[i32],
) -> BTreeMap<i32, i8> {
    let mut labels = BTreeMap::new();
    let mut queue = VecDeque::new();
    for &tid in seed_positive {
        if mesh.is_triangle(tid) && labels.insert(tid, 1i8).is_none() {
            queue.push_back(tid);
        }
    }
    while let Some(tid) = queue.pop_front() {
        let te = mesh.get_tri_edges(tid);
        for c in 0..3 {
            let eid = te.get(c);
            if !mesh.is_edge(eid) || barrier_edges.contains(&eid) {
                continue;
            }
            let et = mesh.edges[eid as usize].tri;
            let other = if et.a == tid { et.b } else { et.a };
            if other != INVALID_ID && !labels.contains_key(&other) {
                labels.insert(other, 1);
                queue.push_back(other);
            }
        }
    }
    for tid in 0..mesh.max_triangle_id() {
        if mesh.is_triangle(tid) {
            labels.entry(tid).or_insert(-1);
        }
    }
    labels
}

/// Compute Euclidean distance from point `p` to line segment `(a, b)`.
fn point_segment_dist(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab = FMathd::sub3(b, a);
    let len_sq = FMathd::dot3(ab, ab);
    let t = if len_sq > FMathd::ZERO_TOLERANCE {
        (FMathd::dot3(FMathd::sub3(p, a), ab) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let proj = FMathd::add3(a, FMathd::scale3(ab, t));
    let d = FMathd::sub3(p, proj);
    FMathd::dot3(d, d).sqrt()
}
