/// Global AI configuration flags matching UE 6 AIConfig.cpp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FAIConfig {
    pub default_acceptance_radius: f32,
    pub finish_move_on_goal_overlap: bool,
    pub accept_partial_paths: bool,
    pub allow_strafing: bool,
    pub enable_bt_logging: bool,
}

impl Default for FAIConfig {
    /// Construct default UE 6 AI configuration parameters.
    fn default() -> Self {
        Self {
            default_acceptance_radius: 5.0,
            finish_move_on_goal_overlap: true,
            accept_partial_paths: true,
            allow_strafing: false,
            enable_bt_logging: false,
        }
    }
}
