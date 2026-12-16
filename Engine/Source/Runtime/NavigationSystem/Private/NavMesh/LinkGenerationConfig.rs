/// Automatic jump/drop-down off-mesh link generation parameters matching UE 6 FNavLinkGenerationJumpConfig.
#[derive(Debug, Clone, PartialEq)]
pub struct FNavLinkGenerationJumpConfig {
    pub enabled: bool,
    pub jump_length: f32,
    pub jump_distance_from_edge: f32,
    pub jump_max_depth: f32,
    pub jump_height: f32,
    pub jump_ends_height_tolerance: f32,
    pub sampling_separation_factor: f32,
    pub filter_distance_threshold: f32,
    pub link_builder_flags: u16,
    pub down_direction_area_class: String,
    pub up_direction_area_class: String,
    pub link_proxy_id: u64,
}

impl Default for FNavLinkGenerationJumpConfig {
    /// Construct jump link generation config with UE 6 defaults.
    fn default() -> Self {
        Self {
            enabled: true,
            jump_length: 150.0,
            jump_distance_from_edge: 10.0,
            jump_max_depth: 150.0,
            jump_height: 50.0,
            jump_ends_height_tolerance: 40.0,
            sampling_separation_factor: 1.0,
            filter_distance_threshold: 80.0,
            link_builder_flags: 0,
            down_direction_area_class: "NavArea_Default".to_string(),
            up_direction_area_class: "NavArea_Default".to_string(),
            link_proxy_id: 0,
        }
    }
}

/// Backwards-compatible alias matching deprecated UE 6 FNavLinkGenerationJumpDownConfig.
pub type FNavLinkGenerationJumpDownConfig = FNavLinkGenerationJumpConfig;
