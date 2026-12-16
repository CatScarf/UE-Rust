use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Checks whether `item` exists in the hierarchy matching UE 6 FRigUnit_ItemExists.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitItemExists {
    pub item: FRigElementKey,
    pub exists: bool,
}

impl FRigUnit for FRigUnitItemExists {
    /// Query `context.hierarchy.index_of(&self.item)`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        self.exists = context.hierarchy.index_of(&self.item).is_some();
    }
}

/// Replaces a substring in an item key's name matching UE 6 FRigUnit_ItemReplace.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitItemReplace {
    pub item: FRigElementKey,
    pub old: String,
    pub new: String,
    pub result: FRigElementKey,
}

impl FRigUnit for FRigUnitItemReplace {
    /// Produce a new FRigElementKey with `old` replaced by `new` in the item's name.
    fn execute(&mut self, _context: &mut FControlRigExecuteContext) {
        let name = if self.old.is_empty() {
            self.item.name.clone()
        } else {
            self.item.name.replace(&self.old, &self.new)
        };
        self.result = FRigElementKey::new(name, self.item.element_type);
    }
}

/// Checks equality of two FRigElementKeys matching UE 6 FRigUnit_ItemEquals / NotEquals.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitItemEquals {
    pub a: FRigElementKey,
    pub b: FRigElementKey,
    pub result: bool,
}

impl FRigUnit for FRigUnitItemEquals {
    /// Evaluate `self.a == self.b`.
    fn execute(&mut self, _context: &mut FControlRigExecuteContext) {
        self.result = self.a == self.b;
    }
}

/// Checks whether `item` has a specific `ERigElementType` matching UE 6 FRigUnit_ItemTypeEquals.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitItemTypeEquals {
    pub item: FRigElementKey,
    pub element_type: ERigElementType,
    pub result: bool,
}

impl FRigUnit for FRigUnitItemTypeEquals {
    /// Evaluate `self.item.element_type == self.element_type`.
    fn execute(&mut self, _context: &mut FControlRigExecuteContext) {
        self.result = self.item.element_type == self.element_type;
    }
}
