use crate::nav_graph_navigation_graph::ANavigationGraph;
use ue_core::transform::FVector;

/// Generator that constructs proximity edges for ANavigationGraph matching UE 6 FNavGraphGenerator.
#[derive(Debug, Clone)]
pub struct FNavGraphGenerator {
    pub max_connection_distance: f64,
    pub is_building: bool,
}

impl Default for FNavGraphGenerator {
    /// Construct a graph generator with default neighbor link range `500.0`.
    fn default() -> Self {
        Self {
            max_connection_distance: 500.0,
            is_building: false,
        }
    }
}

impl FNavGraphGenerator {
    /// Rebuild graph connectivity by linking node pairs within `max_connection_distance`.
    pub fn rebuild_all(&mut self, graph: &mut ANavigationGraph) -> usize {
        self.is_building = true;
        for node in &mut graph.nodes {
            node.edges.clear();
        }
        let max_sq = self.max_connection_distance * self.max_connection_distance;
        let locations: Vec<FVector> = graph.nodes.iter().map(|n| n.location).collect();
        let mut edge_count = 0usize;
        for i in 0..locations.len() {
            for j in (i + 1)..locations.len() {
                let dsq = dist_sq(locations[i], locations[j]);
                if dsq <= max_sq {
                    let cost = dsq.sqrt() as f32;
                    graph.connect_nodes(i, j, cost, true);
                    edge_count += 2;
                }
            }
        }
        self.is_building = false;
        edge_count
    }
}

/// Return squared Euclidean distance between two 3D positions.
fn dist_sq(a: FVector, b: FVector) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}
