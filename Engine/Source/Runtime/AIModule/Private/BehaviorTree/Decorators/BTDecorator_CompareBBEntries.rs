use crate::behavior_tree_types::FBlackboardKeySelector;
use crate::blackboard_component::UBlackboardComponent;
use crate::blackboard_key_type::EBlackboardCompare;
use crate::bt_decorator::UBTDecorator;

/// Equality comparison mode matching UE 6 EBlackBoardEntryComparison.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EBlackBoardEntryComparison {
    #[default]
    Equal = 0,
    NotEqual = 1,
}

/// Two-key blackboard equality decorator matching UE 6 UBTDecorator_CompareBBEntries.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UBTDecorator_CompareBBEntries {
    pub base: UBTDecorator,
    pub operator: EBlackBoardEntryComparison,
    pub blackboard_key_a: FBlackboardKeySelector,
    pub blackboard_key_b: FBlackboardKeySelector,
}

impl UBTDecorator_CompareBBEntries {
    /// Compare key A and key B on `blackboard` under `operator`.
    pub fn calculate_raw_condition_value(&self, blackboard: &UBlackboardComponent) -> bool {
        let ka = blackboard.get_key_id(&self.blackboard_key_a.selected_key_name);
        let kb = blackboard.get_key_id(&self.blackboard_key_b.selected_key_name);
        let is_equal = blackboard.compare_key_values(ka, kb) == EBlackboardCompare::Equal;
        let raw = match self.operator {
            EBlackBoardEntryComparison::Equal => is_equal,
            EBlackBoardEntryComparison::NotEqual => !is_equal,
        };
        self.base.apply_inversion(raw)
    }
}
