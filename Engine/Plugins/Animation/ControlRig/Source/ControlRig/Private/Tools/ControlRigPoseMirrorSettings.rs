use rig_vm::rig_vm_math_library::ERigVMAxis;

/// Per-user ControlRig pose mirroring settings matching UE 6 UControlRigPoseMirrorSettings.
#[derive(Debug, Clone, PartialEq)]
pub struct UControlRigPoseMirrorSettings {
    pub mirror_axis: ERigVMAxis,
    pub axis_to_flip: ERigVMAxis,
    pub mirror_match_tolerance: f64,
}

impl Default for UControlRigPoseMirrorSettings {
    /// Initialize UE 6 default mirror axes (X/X) and tolerance (0.28).
    fn default() -> Self {
        Self {
            mirror_axis: ERigVMAxis::X,
            axis_to_flip: ERigVMAxis::X,
            mirror_match_tolerance: 0.28,
        }
    }
}
