use crate::rig_hierarchy_defines::{ERigMetadataType, FRigElementKey};
use crate::rig_hierarchy_metadata::FRigMetadataValue;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::{ERigMetaDataNameSpace, FControlRigExecuteContext};

/// Checks whether a metadata key exists on `item` matching UE 6 FRigUnit_HasMetadata.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitHasMetadata {
    pub item: FRigElementKey,
    pub name: String,
    pub metadata_type: ERigMetadataType,
    pub namespace: ERigMetaDataNameSpace,
    pub found: bool,
}

impl FRigUnit for FRigUnitHasMetadata {
    /// Query `context.hierarchy.metadata(&self.item, &adapted_name)`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let adapted = context.adapt_metadata_name(&self.name, self.namespace);
        self.found = context.hierarchy.metadata(&self.item, &adapted).is_some();
    }
}

/// Reads a bool metadata entry on `item` matching UE 6 FRigUnit_GetBoolMetadata.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitGetBoolMetadata {
    pub item: FRigElementKey,
    pub name: String,
    pub default_value: bool,
    pub namespace: ERigMetaDataNameSpace,
    pub value: bool,
    pub found: bool,
}

impl FRigUnit for FRigUnitGetBoolMetadata {
    /// Fetch bool metadata value or return `default_value` when absent.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let adapted = context.adapt_metadata_name(&self.name, self.namespace);
        if let Some(meta) = context.hierarchy.metadata(&self.item, &adapted)
            && let FRigMetadataValue::Bool(v) = meta.value
        {
            self.value = v;
            self.found = true;
            return;
        }
        self.value = self.default_value;
        self.found = false;
    }
}

/// Writes a bool metadata entry on `item` matching UE 6 FRigUnit_SetBoolMetadata.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitSetBoolMetadata {
    pub item: FRigElementKey,
    pub name: String,
    pub value: bool,
    pub namespace: ERigMetaDataNameSpace,
    pub success: bool,
}

impl FRigUnit for FRigUnitSetBoolMetadata {
    /// Store `value` under `adapted_name` on `item` in `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let adapted = context.adapt_metadata_name(&self.name, self.namespace);
        self.success = context.hierarchy.set_metadata(
            &self.item,
            &adapted,
            FRigMetadataValue::Bool(self.value),
        );
    }
}
