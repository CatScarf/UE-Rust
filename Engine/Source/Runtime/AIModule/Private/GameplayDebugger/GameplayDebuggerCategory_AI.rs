/// Gameplay debugger AI category data pack matching UE 6 FGameplayDebuggerCategory_AI.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FGameplayDebuggerCategory_AI {
    pub controller_name: String,
    pub pawn_name: String,
    pub movement_base_info: String,
    pub move_status: String,
    pub path_points_count: usize,
    pub debug_lines: Vec<String>,
}

impl FGameplayDebuggerCategory_AI {
    /// Reset collected AI debug strings before re-gathering.
    pub fn reset(&mut self) {
        self.debug_lines.clear();
        self.path_points_count = 0;
    }
}
