/// Gameplay debugger adaptive navigation category matching UE 6 FGameplayDebuggerCategory_AdaptiveNavigation.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FGameplayDebuggerCategory_AdaptiveNavigation {
    pub enabled: bool,
    pub active_tiles: usize,
    pub dirty_tiles: usize,
}
