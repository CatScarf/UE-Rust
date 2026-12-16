/// Gameplay debugger local obstacle grid category matching UE 6 FGameplayDebuggerCategory_NavLocalGrid.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FGameplayDebuggerCategory_NavLocalGrid {
    pub grid_count: usize,
    pub cell_size: f32,
}
