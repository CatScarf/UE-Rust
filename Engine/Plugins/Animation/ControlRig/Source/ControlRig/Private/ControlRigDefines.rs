/// Space mode for transform evaluation matching UE 6 ETransformSpaceMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ETransformSpaceMode {
    LocalSpace,
    #[default]
    GlobalSpace,
    BaseSpace,
    BaseJoint,
    Max,
}

/// Phase selector for transform getter units matching UE 6 ETransformGetterType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ETransformGetterType {
    Initial,
    #[default]
    Current,
    Max,
}

/// Runtime vs editing execution mode matching UE 6 ERigExecutionType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigExecutionType {
    #[default]
    Runtime,
    Editing,
    Max,
}
