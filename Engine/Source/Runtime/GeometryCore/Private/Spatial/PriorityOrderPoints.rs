use crate::math_util::FAxisAlignedBox3d;
use std::collections::BTreeMap;

/// Spatially stratified priority ordering of 3D point clouds matching UE 6 FPriorityOrderPoints.
#[derive(Debug, Default, Clone)]
pub struct FPriorityOrderPoints {
    pub order: Vec<i32>,
}

impl FPriorityOrderPoints {
    /// Compute hierarchical grid-stratified ordering over `points`, preferring highest `importance_weights` per cell.
    pub fn compute_uniform_spacing(
        &mut self,
        points: &[[f64; 3]],
        importance_weights: Option<&[f32]>,
        spatial_levels: usize,
    ) {
        let n = points.len();
        self.order.clear();
        if n == 0 {
            return;
        }
        let mut bounds = FAxisAlignedBox3d::empty();
        for &p in points {
            bounds.contain(p);
        }
        let min = bounds.min;
        let max_dim = (bounds.max[0] - bounds.min[0])
            .max(bounds.max[1] - bounds.min[1])
            .max(bounds.max[2] - bounds.min[2])
            .max(1.0e-6);

        let mut remaining: Vec<usize> = (0..n).collect();
        let levels = spatial_levels.clamp(1, 10);
        for level in 0..levels {
            if remaining.is_empty() {
                break;
            }
            let res = (1usize << level) as f64;
            let cell_size = (max_dim * 1.001) / res;
            let mut best_in_cell: BTreeMap<(i64, i64, i64), (usize, f32)> = BTreeMap::new();
            for &idx in &remaining {
                let p = points[idx];
                let key = (
                    ((p[0] - min[0]) / cell_size).floor() as i64,
                    ((p[1] - min[1]) / cell_size).floor() as i64,
                    ((p[2] - min[2]) / cell_size).floor() as i64,
                );
                let wt = importance_weights
                    .and_then(|w| w.get(idx).copied())
                    .unwrap_or(0.0);
                best_in_cell
                    .entry(key)
                    .and_modify(|cur| {
                        if wt > cur.1 {
                            *cur = (idx, wt);
                        }
                    })
                    .or_insert((idx, wt));
            }
            let mut picked = vec![false; n];
            for (_, (idx, _)) in best_in_cell {
                self.order.push(idx as i32);
                picked[idx] = true;
            }
            remaining.retain(|&idx| !picked[idx]);
        }
        if let Some(weights) = importance_weights {
            remaining.sort_by(|&a, &b| {
                let wa = weights.get(a).copied().unwrap_or(0.0);
                let wb = weights.get(b).copied().unwrap_or(0.0);
                wb.total_cmp(&wa).then(a.cmp(&b))
            });
        }
        for idx in remaining {
            self.order.push(idx as i32);
        }
    }
}
