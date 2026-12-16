use ue_core::transform::FVector;

/// Directed weighted edge in ANavigationGraph matching UE 6 FNavGraphEdge.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FNavGraphEdge {
    pub start_node_id: usize,
    pub end_node_id: usize,
    pub cost: f32,
}

/// Graph node storing world location and outgoing edges matching UE 6 FNavGraphNode.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FNavGraphNode {
    pub owner_id: u64,
    pub location: FVector,
    pub edges: Vec<FNavGraphEdge>,
}

impl FNavGraphNode {
    /// Construct a graph node at `location` with pre-reserved edge capacity.
    pub fn new(owner_id: u64, location: FVector) -> Self {
        Self {
            owner_id,
            location,
            edges: Vec::with_capacity(4),
        }
    }
}

/// Component hosting a single node in a linked navigation graph matching UE 6 UNavigationGraphNodeComponent.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UNavigationGraphNodeComponent {
    pub node: FNavGraphNode,
    pub prev_node_index: Option<usize>,
    pub next_node_index: Option<usize>,
}

/// Actor wrapper for a standalone navigation graph node matching UE 6 ANavigationGraphNode.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ANavigationGraphNode {
    pub node_component: UNavigationGraphNodeComponent,
}

/// Waypoint graph navigation data structure matching UE 6 ANavigationGraph.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ANavigationGraph {
    pub nodes: Vec<FNavGraphNode>,
}

impl ANavigationGraph {
    /// Append a node at `location` and return its node index.
    pub fn add_node(&mut self, owner_id: u64, location: FVector) -> usize {
        let id = self.nodes.len();
        self.nodes.push(FNavGraphNode::new(owner_id, location));
        id
    }

    /// Connect `start_id` to `end_id` with traversal `cost` (and reverse edge if `bidirectional`).
    pub fn connect_nodes(
        &mut self,
        start_id: usize,
        end_id: usize,
        cost: f32,
        bidirectional: bool,
    ) {
        if start_id < self.nodes.len() && end_id < self.nodes.len() {
            self.nodes[start_id].edges.push(FNavGraphEdge {
                start_node_id: start_id,
                end_node_id: end_id,
                cost,
            });
            if bidirectional {
                self.nodes[end_id].edges.push(FNavGraphEdge {
                    start_node_id: end_id,
                    end_node_id: start_id,
                    cost,
                });
            }
        }
    }

    /// Find the node index nearest to `location`, if the graph is non-empty.
    pub fn find_nearest_node(&self, location: FVector) -> Option<usize> {
        self.nodes
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                let da = dist_sq(a.location, location);
                let db = dist_sq(b.location, location);
                da.total_cmp(&db)
            })
            .map(|(idx, _)| idx)
    }
}

/// Return squared Euclidean distance between two 3D points.
fn dist_sq(a: FVector, b: FVector) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}
