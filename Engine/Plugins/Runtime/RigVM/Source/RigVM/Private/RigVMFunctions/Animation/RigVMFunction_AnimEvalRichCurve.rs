use crate::rig_vm_function_anim_rich_curve::FRigVMRuntimeFloatCurve;
use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};

/// Rich curve evaluator node matching UE 6 FRigVMFunction_AnimEvalRichCurve.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigVMFunctionAnimEvalRichCurve {
    pub value: f32,
    pub curve: FRigVMRuntimeFloatCurve,
    pub source_minimum: f32,
    pub source_maximum: f32,
    pub target_minimum: f32,
    pub target_maximum: f32,
    pub result: f32,
}

impl Default for FRigVMFunctionAnimEvalRichCurve {
    /// Construct a curve evaluator with UE 6 [0, 1] -> [0, 1] defaults.
    fn default() -> Self {
        Self {
            value: 0.0,
            curve: FRigVMRuntimeFloatCurve::default(),
            source_minimum: 0.0,
            source_maximum: 1.0,
            target_minimum: 0.0,
            target_maximum: 1.0,
            result: 0.0,
        }
    }
}

impl FRigVMFunctionAnimEvalRichCurve {
    /// Normalize Value, sample Curve when populated, and remap to [TargetMinimum, TargetMaximum].
    pub fn execute(&mut self, log: Option<&mut FRigVMLog>) {
        if (self.source_minimum - self.source_maximum).abs() <= 1.0e-4
            && let Some(vm_log) = log
        {
            vm_log.report(
                FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                "AnimEvalRichCurve",
                0,
                "The source minimum and maximum are the same.",
            );
        }
        let denom = self.source_maximum - self.source_minimum;
        let mut t = if denom.abs() > 1.0e-8 {
            ((self.value - self.source_minimum) / denom).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if self.curve.num_keys() > 0 {
            t = self.curve.eval(t, 0.0);
        }
        self.result = self.target_minimum + (self.target_maximum - self.target_minimum) * t;
    }
}
