use crate::bt_decorator_blackboard_base::UBTDecorator_BlackboardBase;

/// Blackboard object class check decorator matching UE 6 UBTDecorator_IsBBEntryOfClass.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UBTDecorator_IsBBEntryOfClass {
    pub base: UBTDecorator_BlackboardBase,
    pub test_class_name: String,
}

impl UBTDecorator_IsBBEntryOfClass {
    /// Evaluate whether `object_class_name` matches `test_class_name`.
    pub fn test_class(&self, object_class_name: Option<&str>) -> bool {
        let raw = object_class_name
            .map(|c| !self.test_class_name.is_empty() && c == self.test_class_name)
            .unwrap_or(false);
        self.base.base.apply_inversion(raw)
    }
}
