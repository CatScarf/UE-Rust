use crate::behavior_tree_types::FBlackboardKeySelector;
use crate::bt_decorator::UBTDecorator;
use ue_core::transform::FVector;

/// Path existence query strategy matching UE 6 EPathExistanceQueryType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EPathExistanceQueryType {
    NavmeshRaycast2D = 0,
    #[default]
    HierarchicalQuery = 1,
    RegularPathFinding = 2,
}

/// Navmesh reachability decorator matching UE 6 UBTDecorator_DoesPathExist.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UBTDecorator_DoesPathExist {
    pub base: UBTDecorator,
    pub blackboard_key_a: FBlackboardKeySelector,
    pub blackboard_key_b: FBlackboardKeySelector,
    pub use_self: bool,
    pub path_query_type: EPathExistanceQueryType,
}

impl UBTDecorator_DoesPathExist {
    /// Evaluate path reachability between `start` and `end` via `path_check`.
    pub fn evaluate_path<F>(&self, start: FVector, end: FVector, mut path_check: F) -> bool
    where
        F: FnMut(FVector, FVector, EPathExistanceQueryType) -> bool,
    {
        self.base
            .apply_inversion(path_check(start, end, self.path_query_type))
    }
}
