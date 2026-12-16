use crate::movie_scene_entity_manager::FEntityManager;
use crate::movie_scene_entity_system_types::FEntityComponentFilter;

/// Serial-number cached boolean filter result matching UE 6 FCachedEntityFilterResult_Match.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FCachedEntityFilterResult {
    pub filter: FEntityComponentFilter,
    pub serial_number: u64,
    pub has_matches: bool,
}

impl FCachedEntityFilterResult {
    /// Evaluate whether any entity matches `filter`, reusing cached answer while `serial_number` is unchanged.
    pub fn matches(&mut self, manager: &FEntityManager) -> bool {
        if self.serial_number != manager.serial_number {
            self.serial_number = manager.serial_number;
            self.has_matches = !manager.query(&self.filter).is_empty();
        }
        self.has_matches
    }
}
