use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};
use crate::rig_vm_math_library::{ERigVMAnimEasingType, FRigVMMathLibrary};

/// Easing type constant node matching UE 6 FRigVMFunction_AnimEasingType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionAnimEasingType {
    pub easing_type: ERigVMAnimEasingType,
}

impl FRigVMFunctionAnimEasingType {
    /// Execute easing type selector (pass-through no-op).
    pub fn execute(&mut self) {}
}

/// Range-mapped easing evaluator matching UE 6 FRigVMFunction_AnimEasing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionAnimEasing {
    pub value: f32,
    pub easing_type: ERigVMAnimEasingType,
    pub source_minimum: f32,
    pub source_maximum: f32,
    pub target_minimum: f32,
    pub target_maximum: f32,
    pub result: f32,
}

impl Default for FRigVMFunctionAnimEasing {
    /// Construct an easing node with UE 6 [0, 1] -> [0, 1] defaults.
    fn default() -> Self {
        Self {
            value: 0.0,
            easing_type: ERigVMAnimEasingType::Linear,
            source_minimum: 0.0,
            source_maximum: 1.0,
            target_minimum: 0.0,
            target_maximum: 1.0,
            result: 0.0,
        }
    }
}

impl FRigVMFunctionAnimEasing {
    /// Map Value from source range through the selected easing curve into target range.
    pub fn execute(&mut self, log: Option<&mut FRigVMLog>) {
        if (self.source_minimum - self.source_maximum).abs() <= 1.0e-4
            && let Some(vm_log) = log
        {
            vm_log.report(
                FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                "AnimEasing",
                0,
                "The source minimum and maximum are the same.",
            );
        }
        let denom = self.source_maximum - self.source_minimum;
        let norm = if denom.abs() > 1.0e-8 {
            ((self.value - self.source_minimum) / denom).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let eased = FRigVMMathLibrary::ease_float(norm, self.easing_type);
        self.result = self.target_minimum + (self.target_maximum - self.target_minimum) * eased;
    }
}
