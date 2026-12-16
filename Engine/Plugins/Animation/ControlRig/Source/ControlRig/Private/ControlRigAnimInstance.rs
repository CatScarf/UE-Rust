use std::collections::BTreeMap;
use ue_core::transform::FTransform;

/// Proxy storing per-bone transforms and curves driven by a ControlRig component matching UE 6 FControlRigAnimInstanceProxy.
#[derive(Debug, Default, Clone)]
pub struct FControlRigAnimInstanceProxy {
    pub stored_transforms: BTreeMap<u16, FTransform>,
    pub stored_curves: BTreeMap<String, f32>,
    pub delta_time: f32,
}

impl FControlRigAnimInstanceProxy {
    /// Reset stored transforms and curves when initializing the anim instance.
    pub fn initialize(&mut self) {
        self.stored_transforms.clear();
        self.stored_curves.clear();
        self.delta_time = 0.0;
    }

    /// Store a mesh-pose bone transform by compact bone index.
    pub fn set_bone_transform(&mut self, bone_index: u16, transform: FTransform) {
        self.stored_transforms.insert(bone_index, transform);
    }

    /// Store a named animation curve value.
    pub fn set_curve_value(&mut self, curve_name: impl Into<String>, value: f32) {
        self.stored_curves.insert(curve_name.into(), value);
    }

    /// Evaluate stored transforms and curves into caller output buffers.
    pub fn evaluate(
        &self,
        out_pose: &mut [FTransform],
        out_curves: &mut BTreeMap<String, f32>,
    ) -> bool {
        if self.stored_transforms.is_empty() && self.stored_curves.is_empty() {
            return false;
        }
        for (&bone_idx, &xf) in &self.stored_transforms {
            if let Some(slot) = out_pose.get_mut(usize::from(bone_idx)) {
                *slot = xf;
            }
        }
        for (name, &val) in &self.stored_curves {
            out_curves.insert(name.clone(), val);
        }
        true
    }

    /// Record the latest animation delta time on update.
    pub fn update_animation_node(&mut self, delta_time: f32) {
        self.delta_time = delta_time;
    }
}

/// Transient AnimInstance subclass hosting FControlRigAnimInstanceProxy matching UE 6 UControlRigAnimInstance.
#[derive(Debug, Default, Clone)]
pub struct UControlRigAnimInstance {
    pub proxy: FControlRigAnimInstanceProxy,
}

impl UControlRigAnimInstance {
    /// Construct a fresh ControlRig anim instance with an initialized proxy.
    pub fn new() -> Self {
        let mut inst = Self::default();
        inst.proxy.initialize();
        inst
    }

    /// Borrow the underlying anim instance proxy mutably.
    pub fn control_rig_proxy_mut(&mut self) -> &mut FControlRigAnimInstanceProxy {
        &mut self.proxy
    }
}
