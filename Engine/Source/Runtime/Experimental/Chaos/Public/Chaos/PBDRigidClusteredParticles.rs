use ue_core::transform::FVector;

/// Connection between sibling particles carrying a strain or area value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FConnectivityEdge {
    pub sibling: usize,
    pub strain: f32,
}

impl Default for FConnectivityEdge {
    /// Construct an empty connectivity edge.
    fn default() -> Self {
        Self {
            sibling: 0,
            strain: 0.,
        }
    }
}

impl FConnectivityEdge {
    /// Construct an edge from a sibling index and initial strain value.
    pub fn new(sibling: usize, strain: f32) -> Self {
        Self { sibling, strain }
    }

    /// Store a connection area in the shared compatibility field.
    pub fn set_area(&mut self, area: f32) {
        self.strain = area;
    }

    /// Read the connection area stored in the compatibility field.
    pub fn get_area(&self) -> f32 {
        self.strain
    }
}

/// Array of sibling connectivity edges.
pub type FConnectivityEdgeArray = Vec<FConnectivityEdge>;

/// Cluster identifier stored on clustered rigid particles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FClusterId {
    pub id: Option<usize>,
}

/// State of a clustered particle used by the rigid clustering evolution.
#[derive(Clone, Debug)]
pub struct FPBDRigidClusteredParticle {
    pub cluster_id: FClusterId,
    pub connectivity_edges: FConnectivityEdgeArray,
    pub external_strain: f32,
    pub mass: FVector,
    pub center_of_mass: FVector,
}

impl Default for FPBDRigidClusteredParticle {
    /// Construct an unclustered particle with no connectivity.
    fn default() -> Self {
        Self {
            cluster_id: FClusterId::default(),
            connectivity_edges: Vec::new(),
            external_strain: 0.,
            mass: [0.; 3],
            center_of_mass: [0.; 3],
        }
    }
}
