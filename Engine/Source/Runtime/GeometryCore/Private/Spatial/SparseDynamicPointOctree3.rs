use crate::math_util::{FAxisAlignedBox3d, FMathd};
use crate::spatial_sparse_dynamic_octree3::FSparseDynamicOctree3;
use std::collections::BTreeMap;

/// Dynamic sparse octree specialized for 3D point clouds with k-NN queries matching UE 6 FSparseDynamicPointOctree3.
#[derive(Debug, Default, Clone)]
pub struct FSparseDynamicPointOctree3 {
    pub octree: FSparseDynamicOctree3,
    pub positions: BTreeMap<i32, [f64; 3]>,
}

impl FSparseDynamicPointOctree3 {
    /// Insert point `(point_id, position)` into the point octree.
    pub fn insert_point(&mut self, point_id: i32, position: [f64; 3]) {
        self.positions.insert(point_id, position);
        self.octree.insert_object(
            point_id,
            FAxisAlignedBox3d {
                min: position,
                max: position,
            },
        );
    }

    /// Remove `point_id` from the point octree.
    pub fn remove_point(&mut self, point_id: i32) -> bool {
        self.positions.remove(&point_id);
        self.octree.remove_object(point_id)
    }

    /// Return the single closest point within `distance_threshold` passing `predicate`.
    pub fn find_closest_point<F>(
        &self,
        query_pt: [f64; 3],
        distance_threshold: f64,
        predicate: F,
    ) -> Option<(i32, f64)>
    where
        F: FnMut(i32) -> bool,
    {
        self.find_k_closest_points(query_pt, distance_threshold, 1, predicate)
            .into_iter()
            .next()
    }

    /// Find up to `num_to_find` closest points within `distance_threshold` sorted by ascending squared distance.
    pub fn find_k_closest_points<F>(
        &self,
        query_pt: [f64; 3],
        distance_threshold: f64,
        num_to_find: usize,
        mut predicate: F,
    ) -> Vec<(i32, f64)>
    where
        F: FnMut(i32) -> bool,
    {
        if num_to_find == 0 || distance_threshold <= 0.0 {
            return Vec::new();
        }
        let query_box = FAxisAlignedBox3d {
            min: [
                query_pt[0] - distance_threshold,
                query_pt[1] - distance_threshold,
                query_pt[2] - distance_threshold,
            ],
            max: [
                query_pt[0] + distance_threshold,
                query_pt[1] + distance_threshold,
                query_pt[2] + distance_threshold,
            ],
        };
        let threshold_sq = distance_threshold * distance_threshold;
        let mut hits: Vec<(i32, f64)> = self
            .octree
            .range_query(&query_box)
            .into_iter()
            .filter_map(|pid| {
                if !predicate(pid) {
                    return None;
                }
                let p = *self.positions.get(&pid)?;
                let d = FMathd::sub3(query_pt, p);
                let dist_sq = FMathd::dot3(d, d);
                (dist_sq < threshold_sq).then_some((pid, dist_sq))
            })
            .collect();
        hits.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        hits.truncate(num_to_find);
        hits
    }
}
