use crate::bt_decorator::UBTDecorator;

/// Blueprint-extensible conditional decorator matching UE 6 UBTDecorator_BlueprintBase.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UBTDecorator_BlueprintBase {
    pub base: UBTDecorator,
    pub show_property_details: bool,
    pub check_condition_only_blackboard_changes: bool,
    pub cached_condition_result: bool,
}

impl UBTDecorator_BlueprintBase {
    /// Evaluate condition applying base inversion flag.
    pub fn evaluate_condition(&self) -> bool {
        self.base.apply_inversion(self.cached_condition_result)
    }
}
