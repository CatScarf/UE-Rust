use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Pass-through unit selecting an item key in the rig graph matching UE 6 FRigUnit_Item.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitItem {
    pub item: FRigElementKey,
}

impl FRigUnit for FRigUnitItem {
    /// Preserve `item` unchanged.
    fn execute(&mut self, _context: &mut FControlRigExecuteContext) {}
}

/// Pass-through unit selecting a bone name matching UE 6 FRigUnit_BoneName.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitBoneName {
    pub bone: String,
}

impl FRigUnit for FRigUnitBoneName {
    /// Preserve `bone` unchanged.
    fn execute(&mut self, _context: &mut FControlRigExecuteContext) {}
}

/// Pass-through unit selecting a control name matching UE 6 FRigUnit_ControlName.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitControlName {
    pub control: String,
}

impl FRigUnit for FRigUnitControlName {
    /// Preserve `control` unchanged.
    fn execute(&mut self, _context: &mut FControlRigExecuteContext) {}
}

/// Pass-through unit selecting a space/null name matching UE 6 FRigUnit_SpaceName.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitSpaceName {
    pub space: String,
}

impl FRigUnit for FRigUnitSpaceName {
    /// Preserve `space` unchanged.
    fn execute(&mut self, _context: &mut FControlRigExecuteContext) {}
}

/// Construct a bone key from a name matching UE 6 FRigUnit_BoneName conversion.
pub fn bone_key(name: impl Into<String>) -> FRigElementKey {
    FRigElementKey::new(name, ERigElementType::Bone)
}
