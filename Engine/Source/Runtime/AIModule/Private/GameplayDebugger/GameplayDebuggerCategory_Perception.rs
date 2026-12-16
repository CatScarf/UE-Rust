/// Gameplay debugger per-agent perception category matching UE 6 FGameplayDebuggerCategory_Perception.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FGameplayDebuggerCategory_Perception {
    pub dominant_sense_name: String,
    pub perceived_actor_count: usize,
    pub active_stimuli_lines: Vec<String>,
}
