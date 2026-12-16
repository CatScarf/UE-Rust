/// Gameplay debugger EQS category matching UE 6 FGameplayDebuggerCategory_EQS.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FGameplayDebuggerCategory_EQS {
    pub query_name: String,
    pub item_count: usize,
    pub max_shown_items: usize,
    pub draw_failed_items: bool,
}
