/// Single keyframe in a RigVM float curve matching FRuntimeFloatCurve key data.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMRichCurveKey {
    pub time: f32,
    pub value: f32,
}

/// Piecewise-linear/clamped runtime float curve backing RigVM animation curve nodes.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigVMRuntimeFloatCurve {
    pub keys: Vec<FRigVMRichCurveKey>,
}

impl FRigVMRuntimeFloatCurve {
    /// Return the number of curve keyframes.
    pub fn num_keys(&self) -> usize {
        self.keys.len()
    }

    /// Evaluate the curve at time t, returning default_value if empty.
    pub fn eval(&self, t: f32, default_value: f32) -> f32 {
        if self.keys.is_empty() {
            return default_value;
        }
        if self.keys.len() == 1 || t <= self.keys[0].time {
            return self.keys[0].value;
        }
        let last = self.keys[self.keys.len() - 1];
        if t >= last.time {
            return last.value;
        }
        for pair in self.keys.windows(2) {
            let k0 = pair[0];
            let k1 = pair[1];
            if t >= k0.time && t <= k1.time {
                let dt = k1.time - k0.time;
                if dt.abs() <= 1.0e-8 {
                    return k0.value;
                }
                let alpha = (t - k0.time) / dt;
                return k0.value + (k1.value - k0.value) * alpha;
            }
        }
        last.value
    }
}

/// Rich curve container node matching UE 6 FRigVMFunction_AnimRichCurve.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigVMFunctionAnimRichCurve {
    pub curve: FRigVMRuntimeFloatCurve,
}

impl FRigVMFunctionAnimRichCurve {
    /// Execute curve provider (no-op container matching UE 6).
    pub fn execute(&mut self) {}
}
