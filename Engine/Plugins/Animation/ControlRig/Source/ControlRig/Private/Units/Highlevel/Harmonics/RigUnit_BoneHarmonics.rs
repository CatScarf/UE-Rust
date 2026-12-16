use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_quaternion::FRigVMFunctionMathQuaternionOps;
use rig_vm::rig_vm_math_library::ERigVMEulerRotationOrder;

/// Single bone entry driven by a harmonic wave matching UE 6 FRigUnit_BoneHarmonics_BoneTarget.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigUnitBoneHarmonicsBoneTarget {
    pub bone: String,
    pub ratio: f32,
}

/// Applies sinusoidal rotational waves across bone targets matching UE 6 FRigUnit_BoneHarmonics.
#[derive(Debug, Clone)]
pub struct FRigUnitBoneHarmonics {
    pub bones: Vec<FRigUnitBoneHarmonicsBoneTarget>,
    pub wave_speed: [f64; 3],
    pub wave_frequency: [f64; 3],
    pub wave_amplitude: [f64; 3],
    pub wave_offset: [f64; 3],
    pub wave_noise: [f64; 3],
    pub rotation_order: ERigVMEulerRotationOrder,
    pub propagate_to_children: bool,
    pub wave_time: [f64; 3],
    pub cached_items: Vec<FCachedRigElement>,
}

impl Default for FRigUnitBoneHarmonics {
    /// Initialize with 1 Hz wave speed, 45 deg amplitude, and XYZ rotation order.
    fn default() -> Self {
        Self {
            bones: Vec::new(),
            wave_speed: [1.0; 3],
            wave_frequency: [1.0; 3],
            wave_amplitude: [45.0, 0.0, 0.0],
            wave_offset: [0.0; 3],
            wave_noise: [0.0; 3],
            rotation_order: ERigVMEulerRotationOrder::Xyz,
            propagate_to_children: false,
            wave_time: [0.0; 3],
            cached_items: Vec::new(),
        }
    }
}

impl FRigUnit for FRigUnitBoneHarmonics {
    /// Advance wave phase by `delta_time` and apply sinusoidal Euler offsets to each bone.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let dt = f64::from(context.delta_time);
        for c in 0..3 {
            self.wave_time[c] += self.wave_speed[c] * dt;
        }
        for target in &self.bones {
            let key = FRigElementKey::new(target.bone.clone(), ERigElementType::Bone);
            let Some(idx) = context.hierarchy.index_of(&key) else {
                continue;
            };
            let r = f64::from(target.ratio);
            let euler = [
                (self.wave_time[0] + self.wave_offset[0] + self.wave_frequency[0] * r).sin()
                    * self.wave_amplitude[0],
                (self.wave_time[1] + self.wave_offset[1] + self.wave_frequency[1] * r).sin()
                    * self.wave_amplitude[1],
                (self.wave_time[2] + self.wave_offset[2] + self.wave_frequency[2] * r).sin()
                    * self.wave_amplitude[2],
            ];
            let delta_q = FRigVMFunctionMathQuaternionOps::from_euler(euler, self.rotation_order);
            let mut xf = context
                .hierarchy
                .get_transform(idx, ERigTransformType::CurrentLocal);
            xf.rotation = FRigVMFunctionMathQuaternionOps::mul(xf.rotation, delta_q);
            context.hierarchy.set_transform(
                idx,
                xf,
                ERigTransformType::CurrentLocal,
                self.propagate_to_children,
            );
        }
    }
}
