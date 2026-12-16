use navigation_system::nav_filters_navigation_query_filter::{
    FNavigationQueryFilter, UNavigationQueryFilter,
};

/// Query filter inheriting the owning AIController's default navigation filter matching UE 6 UNavFilter_AIControllerDefault.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UNavFilter_AIControllerDefault {
    pub base: UNavigationQueryFilter,
}

impl UNavFilter_AIControllerDefault {
    /// Resolve this filter into `out_filter` using `controller_default_filter` if supplied.
    pub fn initialize_for_controller(
        &self,
        controller_default_filter: Option<&FNavigationQueryFilter>,
        out_filter: &mut FNavigationQueryFilter,
    ) {
        if let Some(src) = controller_default_filter {
            *out_filter = src.clone();
        } else {
            self.base.initialize_filter(out_filter, |_| None);
        }
    }
}
