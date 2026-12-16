use crate::bt_composite_node::{EBTCompositeKind, UBTCompositeNode};

/// Background termination policy matching UE 6 EBTParallelMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EBTParallelMode {
    #[default]
    AbortBackground = 0,
    WaitForBackground = 1,
}

/// Main-task plus background-subtree composite matching UE 6 UBTComposite_SimpleParallel.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTComposite_SimpleParallel {
    pub base: UBTCompositeNode,
    pub finish_mode: EBTParallelMode,
}

impl Default for UBTComposite_SimpleParallel {
    /// Initialize simple parallel composite defaulting to AbortBackground.
    fn default() -> Self {
        Self {
            base: UBTCompositeNode::new("SimpleParallel", EBTCompositeKind::SimpleParallel),
            finish_mode: EBTParallelMode::AbortBackground,
        }
    }
}
