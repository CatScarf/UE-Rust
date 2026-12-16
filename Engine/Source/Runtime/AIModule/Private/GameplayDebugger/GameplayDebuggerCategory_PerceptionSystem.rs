/// Gameplay debugger world perception system category matching UE 6 FGameplayDebuggerCategory_PerceptionSystem.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FGameplayDebuggerCategory_PerceptionSystem {
    pub registered_listeners: usize,
    pub registered_senses: usize,
    pub pending_stimuli: usize,
}
