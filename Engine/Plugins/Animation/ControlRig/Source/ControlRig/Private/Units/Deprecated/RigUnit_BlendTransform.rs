use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use ue_core::transform::{FQuat, FTransform};

/// Weighted transform target matching UE 6 FBlendTarget.
#[derive(Debug, Clone, PartialEq)]
pub struct FBlendTarget {
    pub transform: FTransform,
    pub weight: f32,
}

impl Default for FBlendTarget {
    /// Initialize with identity transform and unit weight.
    fn default() -> Self {
        Self {
            transform: FTransform::identity(),
            weight: 1.0,
        }
    }
}

/// Legacy multi-target transform blender matching UE 6 FRigUnit_BlendTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitBlendTransform {
    pub source: FTransform,
    pub targets: Vec<FBlendTarget>,
    pub result: FTransform,
}

impl Default for FRigUnitBlendTransform {
    /// Initialize with identity source and result transforms.
    fn default() -> Self {
        Self {
            source: FTransform::identity(),
            targets: Vec::new(),
            result: FTransform::identity(),
        }
    }
}

impl FRigUnit for FRigUnitBlendTransform {
    /// Blend `source` toward weighted `targets` with shortest-arc quaternion accumulation.
    fn execute(&mut self, _context: &mut FControlRigExecuteContext) {
        let mut total_w: f64 = self
            .targets
            .iter()
            .map(|t| f64::from(t.weight.max(0.0)))
            .sum();
        if total_w <= 1.0e-6 {
            self.result = self.source;
            return;
        }
        let mut t_acc = [0.0f64; 3];
        let mut s_acc = [0.0f64; 3];
        let mut q_acc = [0.0f64; 4];
        let mut ref_q: Option<[f64; 4]> = None;
        if total_w < 1.0 {
            let src_w = 1.0 - total_w;
            total_w = 1.0;
            for c in 0..3 {
                t_acc[c] += self.source.translation[c] * src_w;
                s_acc[c] += self.source.scale[c] * src_w;
            }
            for c in 0..4 {
                q_acc[c] += self.source.rotation.0[c] * src_w;
            }
            ref_q = Some(self.source.rotation.0);
        }
        for target in &self.targets {
            let w = f64::from(target.weight.max(0.0));
            if w <= 0.0 {
                continue;
            }
            let q = target.transform.rotation.0;
            let sign = if let Some(rq) = ref_q {
                if rq[0] * q[0] + rq[1] * q[1] + rq[2] * q[2] + rq[3] * q[3] < 0.0 {
                    -1.0
                } else {
                    1.0
                }
            } else {
                ref_q = Some(q);
                1.0
            };
            for c in 0..3 {
                t_acc[c] += target.transform.translation[c] * w;
                s_acc[c] += target.transform.scale[c] * w;
            }
            for c in 0..4 {
                q_acc[c] += q[c] * sign * w;
            }
        }
        let inv = 1.0 / total_w;
        for c in 0..3 {
            t_acc[c] *= inv;
            s_acc[c] *= inv;
        }
        let q_len =
            (q_acc[0] * q_acc[0] + q_acc[1] * q_acc[1] + q_acc[2] * q_acc[2] + q_acc[3] * q_acc[3])
                .sqrt();
        if q_len > 1.0e-8 {
            for c in &mut q_acc {
                *c /= q_len;
            }
        } else {
            q_acc = [0.0, 0.0, 0.0, 1.0];
        }
        self.result = FTransform {
            rotation: FQuat(q_acc),
            translation: t_acc,
            scale: s_acc,
        };
    }
}
