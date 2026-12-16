use crate::k_means::FClusterKMeans;
use crate::math_util::FMathd;

/// Face normal clustering configuration matching UE 6 UE::Geometry::NormalClustering.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FNormalClusteringOptions {
    pub num_clusters: usize,
    pub max_iterations: usize,
    pub normal_angle_threshold_deg: f64,
}

impl Default for FNormalClusteringOptions {
    /// Initialize with 6 canonical clusters, 200 iterations, and 30-degree merge threshold.
    fn default() -> Self {
        Self {
            num_clusters: 6,
            max_iterations: 200,
            normal_angle_threshold_deg: 30.0,
        }
    }
}

/// Groups mesh face normals into coherent clusters matching UE 6 FaceNormalClustering.
pub struct FFaceNormalClustering;

impl FFaceNormalClustering {
    /// Cluster unit face `normals` into `options.num_clusters` groups, returning `(cluster_ids, unit_cluster_normals)`.
    pub fn cluster_normals(
        normals: &[[f64; 3]],
        options: &FNormalClusteringOptions,
    ) -> (Vec<usize>, Vec<[f64; 3]>) {
        let mut kmeans = FClusterKMeans::new(options.max_iterations);
        kmeans.compute_clusters_k_means(normals, options.num_clusters);
        let unit_centers = kmeans
            .cluster_centers
            .into_iter()
            .map(FMathd::normalized3)
            .collect();
        (kmeans.cluster_ids, unit_centers)
    }
}
