use crate::math_util::FMathd;

/// K-Means clustering solver over 3D points matching UE 6 UE::Geometry::FClusterKMeans.
#[derive(Debug, Default, Clone)]
pub struct FClusterKMeans {
    pub max_iterations: usize,
    pub cluster_centers: Vec<[f64; 3]>,
    pub cluster_ids: Vec<usize>,
    pub cluster_sizes: Vec<usize>,
}

impl FClusterKMeans {
    /// Construct a K-Means clusterer with `max_iterations` cap (default `500`).
    pub fn new(max_iterations: usize) -> Self {
        Self {
            max_iterations: max_iterations.max(1),
            cluster_centers: Vec::new(),
            cluster_ids: Vec::new(),
            cluster_sizes: Vec::new(),
        }
    }

    /// Partition `points` into up to `k` clusters using farthest-point initialization and Lloyd's iterations.
    pub fn compute_clusters_k_means(&mut self, points: &[[f64; 3]], k: usize) -> usize {
        self.cluster_centers.clear();
        self.cluster_ids.clear();
        self.cluster_sizes.clear();
        if points.is_empty() || k == 0 {
            return 0;
        }
        let k = k.min(points.len());
        self.cluster_centers.push(points[0]);
        let mut min_dist_sq = vec![f64::MAX; points.len()];
        for _ in 1..k {
            let last = *self.cluster_centers.last().unwrap_or(&points[0]);
            let mut farthest_idx = 0usize;
            let mut farthest_d = -1.0f64;
            for (i, &p) in points.iter().enumerate() {
                let d = FMathd::dist_sq3(p, last);
                if d < min_dist_sq[i] {
                    min_dist_sq[i] = d;
                }
                if min_dist_sq[i] > farthest_d {
                    farthest_d = min_dist_sq[i];
                    farthest_idx = i;
                }
            }
            self.cluster_centers.push(points[farthest_idx]);
        }

        self.cluster_ids = vec![0usize; points.len()];
        self.cluster_sizes = vec![0usize; k];
        let mut sums = vec![[0.0f64; 3]; k];
        for _ in 0..self.max_iterations {
            let mut changed = false;
            self.cluster_sizes.fill(0);
            sums.fill([0.0; 3]);
            for (i, &p) in points.iter().enumerate() {
                let mut best_c = 0usize;
                let mut best_d = f64::MAX;
                for (c, &center) in self.cluster_centers.iter().enumerate() {
                    let d = FMathd::dist_sq3(p, center);
                    if d < best_d {
                        best_d = d;
                        best_c = c;
                    }
                }
                if self.cluster_ids[i] != best_c {
                    self.cluster_ids[i] = best_c;
                    changed = true;
                }
                self.cluster_sizes[best_c] += 1;
                sums[best_c] = FMathd::add3(sums[best_c], p);
            }
            for c in 0..k {
                if self.cluster_sizes[c] > 0 {
                    self.cluster_centers[c] =
                        FMathd::scale3(sums[c], 1.0 / self.cluster_sizes[c] as f64);
                }
            }
            if !changed {
                break;
            }
        }
        self.cluster_centers.len()
    }
}
