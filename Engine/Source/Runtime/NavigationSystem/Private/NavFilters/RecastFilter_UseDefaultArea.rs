use crate::nav_filters_navigation_query_filter::{FNavigationQueryFilter, UNavigationQueryFilter};

/// Query filter preset using only the default walkable navigation area matching UE 6 URecastFilter_UseDefaultArea.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct URecastFilter_UseDefaultArea {
    pub base: UNavigationQueryFilter,
}

impl URecastFilter_UseDefaultArea {
    /// Initialize `filter` with default area cost `1.0` and all default flags included.
    pub fn initialize_filter<F>(&self, filter: &mut FNavigationQueryFilter, resolve_area_id: F)
    where
        F: FnMut(&str) -> Option<u8>,
    {
        self.base.initialize_filter(filter, resolve_area_id);
    }
}
