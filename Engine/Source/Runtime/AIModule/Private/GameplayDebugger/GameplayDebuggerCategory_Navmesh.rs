/// Gameplay debugger navmesh overlay category matching UE 6 FGameplayDebuggerCategory_Navmesh.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FGameplayDebuggerCategory_Navmesh {
    pub nav_data_name: String,
    pub num_tiles: usize,
    pub num_running_tasks: usize,
    pub num_remaining_tasks: usize,
}
