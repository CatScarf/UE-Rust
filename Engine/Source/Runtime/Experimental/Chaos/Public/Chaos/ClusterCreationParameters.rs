use ue_core::transform::FVector;

/// Connection graph generation method used by cluster creation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EConnectionMethod {
    PointImplicit,
    DelaunayTriangulation,
    MinimalSpanningSubsetDelaunayTriangulation,
    PointImplicitAugmentedWithMinimalDelaunay,
    BoundsOverlapFilteredDelaunayTriangulation,
    None,
}

/// Parameters controlling cluster creation and connection graph generation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FClusterCreationParameters {
    pub collision_thickness_percent: f64,
    pub max_num_connections: i32,
    pub clean_collision_particles: bool,
    pub copy_collision_particles: bool,
    pub generate_connection_graph: bool,
    pub connection_method: EConnectionMethod,
    pub connection_graph_bounds_filtering_margin: f64,
    pub collision_particles: Option<usize>,
    pub cluster_particle_handle: Option<usize>,
    pub scale: FVector,
    pub is_anchored: bool,
    pub enable_strain_on_collision: bool,
}

impl Default for FClusterCreationParameters {
    /// Construct the upstream defaults.
    fn default() -> Self {
        Self {
            collision_thickness_percent: 0.3,
            max_num_connections: 100,
            clean_collision_particles: true,
            copy_collision_particles: true,
            generate_connection_graph: true,
            connection_method: EConnectionMethod::MinimalSpanningSubsetDelaunayTriangulation,
            connection_graph_bounds_filtering_margin: 0.,
            collision_particles: None,
            cluster_particle_handle: None,
            scale: [1.; 3],
            is_anchored: false,
            enable_strain_on_collision: true,
        }
    }
}
