use ue_core::transform::FVector;

/// Debug rendering helper for ANavigationTestingActor paths matching UE 6 UNavTestRenderingComponent.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UNavTestRenderingComponent {
    pub show_best_path: bool,
    pub show_node_pool: bool,
    pub path_points: Vec<FVector>,
}

impl UNavTestRenderingComponent {
    /// Update cached debug path polyline points.
    pub fn set_debug_path(&mut self, points: Vec<FVector>) {
        self.path_points = points;
    }
}
