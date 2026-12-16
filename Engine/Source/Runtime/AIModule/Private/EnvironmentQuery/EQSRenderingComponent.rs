use crate::env_query_types::FEnvQueryItem;

/// Editor/debug visualization component for EQS items matching UE 6 UEQSRenderingComponent.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UEQSRenderingComponent {
    pub draw_only_when_selected: bool,
    pub highlight_range_pct: f32,
    pub draw_labels: bool,
    pub draw_failed_items: bool,
    pub cached_items: Vec<FEnvQueryItem>,
}

impl UEQSRenderingComponent {
    /// Cache scored EQS items for visualization rendering.
    pub fn update_debug_items(&mut self, items: Vec<FEnvQueryItem>) {
        self.cached_items = items;
    }
}
