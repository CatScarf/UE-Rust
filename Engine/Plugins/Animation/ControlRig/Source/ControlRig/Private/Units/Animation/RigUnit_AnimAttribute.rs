use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Animation attribute value read or written by FRigUnit_GetAnimAttribute / FRigUnit_SetAnimAttribute.
#[derive(Debug, Clone, PartialEq)]
pub enum FAnimAttributeValue {
    Int(i32),
    Float(f32),
    String(String),
    Vector([f64; 3]),
    Quat([f64; 4]),
}

/// Rig unit reading a named animation attribute on a bone matching UE 6 FRigUnit_GetAnimAttribute.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitGetAnimAttribute {
    pub name: String,
    pub bone_name: String,
    pub cached_bone_index: i32,
    pub value: String,
    pub found: bool,
}

impl FRigUnit for FRigUnitGetAnimAttribute {
    /// Look up `(name, cached_bone_index)` inside `context.unit_context.anim_attributes`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.name.is_empty() {
            self.found = false;
            return;
        }
        let bone_idx = if self.bone_name.is_empty() {
            0
        } else {
            self.cached_bone_index.max(0)
        };
        if let Some(val) = context
            .unit_context
            .anim_attributes
            .get(&(self.name.clone(), bone_idx))
        {
            self.value = val.clone();
            self.found = true;
        } else {
            self.found = false;
        }
    }
}

/// Rig unit writing a named animation attribute onto a bone matching UE 6 FRigUnit_SetAnimAttribute.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitSetAnimAttribute {
    pub name: String,
    pub bone_name: String,
    pub cached_bone_index: i32,
    pub value: String,
}

impl FRigUnit for FRigUnitSetAnimAttribute {
    /// Store `(name, cached_bone_index) -> value` into `context.unit_context.anim_attributes`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.name.is_empty() {
            return;
        }
        let bone_idx = if self.bone_name.is_empty() {
            0
        } else {
            self.cached_bone_index.max(0)
        };
        context
            .unit_context
            .anim_attributes
            .insert((self.name.clone(), bone_idx), self.value.clone());
    }
}
