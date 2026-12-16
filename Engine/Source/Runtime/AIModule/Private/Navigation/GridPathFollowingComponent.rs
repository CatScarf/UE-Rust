use crate::UPathFollowingComponent;
use crate::navigation_nav_local_grid_manager::UNavLocalGridManager;
use ue_core::transform::FVector;

/// Path following component detouring around local obstacle grids matching UE 6 UGridPathFollowingComponent.
#[derive(Default)]
pub struct UGridPathFollowingComponent {
    pub base: UPathFollowingComponent,
    pub active_detour_points: Vec<FVector>,
}

impl UGridPathFollowingComponent {
    /// Query `grid_manager` for a local obstacle detour from `current_pos` to `target_pos`.
    pub fn update_local_detour(
        &mut self,
        grid_manager: &UNavLocalGridManager,
        current_pos: FVector,
        target_pos: FVector,
    ) -> bool {
        if let Some(pts) = grid_manager.find_path(current_pos, target_pos) {
            self.active_detour_points = pts;
            true
        } else {
            self.active_detour_points.clear();
            false
        }
    }
}
