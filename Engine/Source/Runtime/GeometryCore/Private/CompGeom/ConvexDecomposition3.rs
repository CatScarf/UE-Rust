use crate::convex_hull3::FConvexHull3d;
use crate::index_util::FIndex3i;
use crate::k_means::FClusterKMeans;

/// Single convex piece produced by FConvexDecomposition3.
#[derive(Debug, Default, Clone)]
pub struct FConvexDecompositionPart {
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<FIndex3i>,
}

/// Approximate 3D convex decomposition solver matching UE 6 FConvexDecomposition3.
#[derive(Debug, Default, Clone)]
pub struct FConvexDecomposition3 {
    pub decompositions: Vec<FConvexDecompositionPart>,
}

impl FConvexDecomposition3 {
    /// Decompose `points` into up to `max_parts` convex hulls using K-Means spatial partitioning + FConvexHull3d.
    pub fn compute(&mut self, points: &[[f64; 3]], max_parts: usize) -> usize {
        self.decompositions.clear();
        if points.len() < 4 || max_parts == 0 {
            return 0;
        }
        let mut kmeans = FClusterKMeans::new(100);
        let num_clusters = kmeans.compute_clusters_k_means(points, max_parts);
        let mut buckets: Vec<Vec<[f64; 3]>> = vec![Vec::new(); num_clusters];
        for (i, &cid) in kmeans.cluster_ids.iter().enumerate() {
            if let Some(bucket) = buckets.get_mut(cid) {
                bucket.push(points[i]);
            }
        }
        for bucket in buckets {
            if bucket.len() < 4 {
                continue;
            }
            let mut hull = FConvexHull3d::default();
            if hull.solve(&bucket) {
                self.decompositions.push(FConvexDecompositionPart {
                    vertices: bucket,
                    triangles: hull.triangles,
                });
            }
        }
        self.decompositions.len()
    }
}
