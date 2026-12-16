use crate::navigation_path::FNavigationPath;
use crate::navigation_system_types::FNavAgentProperties;
use ue_core::transform::FVector;

/// Editor and runtime pathfinding diagnostic actor matching UE 6 ANavigationTestingActor.
#[derive(Debug, Clone)]
pub struct ANavigationTestingActor {
    pub nav_agent_props: FNavAgentProperties,
    pub query_extent: FVector,
    pub location: FVector,
    pub other_actor_location: Option<FVector>,
    pub search_start: bool,
    pub show_step_flag: bool,
    pub show_best_path: bool,
    pub show_node_pool: bool,
    pub path_exist: bool,
    pub path_is_partial: bool,
    pub path_search_out_of_nodes: bool,
    pub pathfinding_time_ms: f32,
    pub path_cost: f64,
    pub pathfinding_steps: i32,
    pub last_path: Option<FNavigationPath>,
}

impl Default for ANavigationTestingActor {
    /// Construct a navigation testing actor with UE 6 default query extent `(50, 50, 250)`.
    fn default() -> Self {
        Self {
            nav_agent_props: FNavAgentProperties::default(),
            query_extent: [50.0, 50.0, 250.0],
            location: [0.0; 3],
            other_actor_location: None,
            search_start: true,
            show_step_flag: false,
            show_best_path: true,
            show_node_pool: false,
            path_exist: false,
            path_is_partial: false,
            path_search_out_of_nodes: false,
            pathfinding_time_ms: 0.0,
            path_cost: 0.0,
            pathfinding_steps: 0,
            last_path: None,
        }
    }
}

impl ANavigationTestingActor {
    /// Record a freshly evaluated path result and update summary diagnostics.
    pub fn record_path_result(&mut self, path: Option<FNavigationPath>, elapsed_ms: f32) {
        self.pathfinding_time_ms = elapsed_ms;
        if let Some(p) = path {
            self.path_exist = p.is_valid();
            self.path_is_partial = p.is_partial;
            self.path_search_out_of_nodes = p.reached_search_limit;
            self.path_cost = p.get_length();
            self.last_path = Some(p);
        } else {
            self.path_exist = false;
            self.path_is_partial = false;
            self.path_cost = 0.0;
            self.last_path = None;
        }
    }
}
