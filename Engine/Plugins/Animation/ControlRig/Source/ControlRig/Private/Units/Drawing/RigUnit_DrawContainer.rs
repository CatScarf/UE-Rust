use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::FTransform;

/// Read a named draw instruction's color and transform matching UE 6 FRigUnit_DrawContainerGetInstruction.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitDrawContainerGetInstruction {
    pub instruction_name: String,
    pub color: FRigVMLinearColor,
    pub transform: FTransform,
}

impl Default for FRigUnitDrawContainerGetInstruction {
    /// Initialize with red color and identity transform matching UE 6.
    fn default() -> Self {
        Self {
            instruction_name: String::new(),
            color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            transform: FTransform::identity(),
        }
    }
}

impl FRigUnit for FRigUnitDrawContainerGetInstruction {
    /// Look up `instruction_name` inside `context.draw_interface.container.instructions`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if let Some(instr) = context
            .draw_interface
            .container
            .instructions
            .iter()
            .find(|i| i.name.eq_ignore_ascii_case(&self.instruction_name))
        {
            self.color = instr.color;
            self.transform = instr.transform;
        }
    }
}

/// Update color on a named draw instruction matching UE 6 FRigUnit_DrawContainerSetColor.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigUnitDrawContainerSetColor {
    pub instruction_name: String,
    pub color: FRigVMLinearColor,
}

impl FRigUnit for FRigUnitDrawContainerSetColor {
    /// Apply `color` to any matching draw instruction.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        for instr in &mut context.draw_interface.container.instructions {
            if instr.name.eq_ignore_ascii_case(&self.instruction_name) {
                instr.color = self.color;
            }
        }
    }
}

/// Update thickness on a named draw instruction matching UE 6 FRigUnit_DrawContainerSetThickness.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigUnitDrawContainerSetThickness {
    pub instruction_name: String,
    pub thickness: f32,
}

impl FRigUnit for FRigUnitDrawContainerSetThickness {
    /// Apply `thickness` to any matching draw instruction.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        for instr in &mut context.draw_interface.container.instructions {
            if instr.name.eq_ignore_ascii_case(&self.instruction_name) {
                instr.thickness = self.thickness;
            }
        }
    }
}

/// Update transform on a named draw instruction matching UE 6 FRigUnit_DrawContainerSetTransform.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitDrawContainerSetTransform {
    pub instruction_name: String,
    pub transform: FTransform,
}

impl Default for FRigUnitDrawContainerSetTransform {
    /// Initialize with identity transform.
    fn default() -> Self {
        Self {
            instruction_name: String::new(),
            transform: FTransform::identity(),
        }
    }
}

impl FRigUnit for FRigUnitDrawContainerSetTransform {
    /// Apply `transform` to any matching draw instruction.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        for instr in &mut context.draw_interface.container.instructions {
            if instr.name.eq_ignore_ascii_case(&self.instruction_name) {
                instr.transform = self.transform;
            }
        }
    }
}
