use crate::navigation_system_types::FNavBox;

/// Editor-time navigation build and selection hooks matching UE 6 INavigationSystemEditorInterface.
pub trait INavigationSystemEditorInterface {
    /// Request an editor-triggered rebuild of navigation data inside `bounds`.
    fn on_navigation_bounds_updated(&mut self, bounds: FNavBox);

    /// Notify editor UI that navigation build progress changed (`0.0..=1.0`).
    fn on_navigation_build_progress(&mut self, remaining_tiles: usize, total_tiles: usize);
}

/// Default no-op editor navigation interface recording last reported status.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FDefaultNavigationSystemEditorInterface {
    pub last_updated_bounds: FNavBox,
    pub remaining_tiles: usize,
    pub total_tiles: usize,
}

impl INavigationSystemEditorInterface for FDefaultNavigationSystemEditorInterface {
    /// Record the most recently invalidated navigation bounds.
    fn on_navigation_bounds_updated(&mut self, bounds: FNavBox) {
        self.last_updated_bounds = bounds;
    }

    /// Record the latest tile build progress counts.
    fn on_navigation_build_progress(&mut self, remaining_tiles: usize, total_tiles: usize) {
        self.remaining_tiles = remaining_tiles;
        self.total_tiles = total_tiles;
    }
}
