use crate::blackboard_component::UBlackboardComponent;
use crate::blackboard_key_type::{
    EArithmeticKeyOperation, EBasicKeyOperation, ETextKeyOperation, FBlackboardValue,
};
use crate::blackboard_key_type_float::UBlackboardKeyType_Float;
use crate::blackboard_key_type_int::UBlackboardKeyType_Int;
use crate::blackboard_key_type_string::UBlackboardKeyType_String;
use crate::bt_decorator_blackboard_base::UBTDecorator_BlackboardBase;

/// Blackboard value comparison decorator matching UE 6 UBTDecorator_Blackboard.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBTDecorator_Blackboard {
    pub base: UBTDecorator_BlackboardBase,
    pub basic_op: EBasicKeyOperation,
    pub arithmetic_op: EArithmeticKeyOperation,
    pub text_op: ETextKeyOperation,
    pub int_value: i32,
    pub float_value: f32,
    pub string_value: String,
}

impl UBTDecorator_Blackboard {
    /// Evaluate condition against the configured key in `blackboard`.
    pub fn calculate_raw_condition_value(&self, blackboard: &UBlackboardComponent) -> bool {
        let key_id = blackboard.get_key_id(&self.base.blackboard_key.selected_key_name);
        let Some(val) = blackboard.get_value(key_id) else {
            return self.base.base.apply_inversion(false);
        };
        let raw = match val {
            FBlackboardValue::Int(_) => {
                UBlackboardKeyType_Int::test_arithmetic(val, self.arithmetic_op, self.int_value)
            }
            FBlackboardValue::Float(_) => {
                UBlackboardKeyType_Float::test_arithmetic(val, self.arithmetic_op, self.float_value)
            }
            FBlackboardValue::String(_) | FBlackboardValue::Name(_) => {
                UBlackboardKeyType_String::test_text(val, self.text_op, &self.string_value)
            }
            _ => val.test_basic(self.basic_op),
        };
        self.base.base.apply_inversion(raw)
    }
}
