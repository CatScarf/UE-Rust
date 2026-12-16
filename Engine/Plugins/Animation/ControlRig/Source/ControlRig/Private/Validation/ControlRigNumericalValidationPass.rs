use crate::control_rig_validation_pass::{
    EControlRigValidationSeverity, FControlRigValidationContext, IControlRigValidationPass,
    IControlRigValidationSubject,
};
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use rig_vm::rig_vm_draw_instruction::ERigVMDepthPriority;
use rig_vm::rig_vm_math_library as math_lib;
use ue_core::transform::FTransform;

const SMALL_NUMBER: f64 = 1.0e-8;

/// Numerical round-trip validation pass matching UE 6 UControlRigNumericalValidationPass.
#[derive(Debug, Clone)]
pub struct UControlRigNumericalValidationPass {
    pub check_controls: bool,
    pub check_bones: bool,
    pub check_curves: bool,
    pub translation_precision: f32,
    pub rotation_precision: f32,
    pub scale_precision: f32,
    pub curve_precision: f32,
    event_name_a: String,
    event_name_b: String,
    captured_pose: Vec<(FRigElementKey, FTransform, f32)>,
}

impl Default for UControlRigNumericalValidationPass {
    /// Initialize precision thresholds matching UE 6 UControlRigNumericalValidationPass defaults.
    fn default() -> Self {
        Self {
            check_controls: true,
            check_bones: true,
            check_curves: true,
            translation_precision: 0.01,
            rotation_precision: 0.01,
            scale_precision: 0.001,
            curve_precision: 0.01,
            event_name_a: String::new(),
            event_name_b: String::new(),
            captured_pose: Vec::new(),
        }
    }
}

impl UControlRigNumericalValidationPass {
    /// Extract rotation angle (radians) and unit axis from a normalized quaternion.
    fn quat_angle_and_axis(q: ue_core::transform::FQuat) -> (f64, [f64; 3]) {
        let qn = math_lib::quat_normalize(q);
        let [x, y, z, w] = qn.0;
        let angle = 2.0 * w.clamp(-1.0, 1.0).acos();
        let s = (x * x + y * y + z * z).sqrt();
        let axis = if s > SMALL_NUMBER {
            [x / s, y / s, z / s]
        } else {
            [1.0, 0.0, 0.0]
        };
        (angle, axis)
    }

    /// Compare two global transforms using UE 6's translation, angle/axis, and scale tolerances.
    fn transforms_match(&self, a: &FTransform, b: &FTransform) -> bool {
        let trans_tol = f64::from(self.translation_precision) + SMALL_NUMBER;
        let rot_tol = f64::from(self.rotation_precision) + SMALL_NUMBER;
        let scale_tol = f64::from(self.scale_precision) + SMALL_NUMBER;
        for i in 0..3 {
            if (a.translation[i] - b.translation[i]).abs() > trans_tol {
                return false;
            }
            if (a.scale[i] - b.scale[i]).abs() > scale_tol {
                return false;
            }
        }
        let (angle_a, axis_a) = Self::quat_angle_and_axis(a.rotation);
        let (angle_b, axis_b) = Self::quat_angle_and_axis(b.rotation);
        if (angle_a - angle_b).abs() > rot_tol {
            return false;
        }
        if angle_a.abs() > SMALL_NUMBER || angle_b.abs() > SMALL_NUMBER {
            for i in 0..3 {
                if (axis_a[i] - axis_b[i]).abs() > rot_tol {
                    return false;
                }
            }
        }
        true
    }
}

impl IControlRigValidationPass for UControlRigNumericalValidationPass {
    /// Return the static pass identifier.
    fn pass_name(&self) -> &'static str {
        "ControlRigNumericalValidationPass"
    }

    /// Reset captured pose and capture the two-event queue when the rig subject changes.
    fn on_subject_changed(
        &mut self,
        subject: &dyn IControlRigValidationSubject,
        _context: &mut FControlRigValidationContext,
    ) {
        self.captured_pose.clear();
        let queue = subject.event_queue();
        if queue.len() == 2 {
            self.event_name_a = queue[0].clone();
            self.event_name_b = queue[1].clone();
        } else {
            self.event_name_a.clear();
            self.event_name_b.clear();
        }
    }

    /// Re-synchronize event names on initialization.
    fn on_initialize(
        &mut self,
        subject: &dyn IControlRigValidationSubject,
        context: &mut FControlRigValidationContext,
    ) {
        self.on_subject_changed(subject, context);
    }

    /// Snapshot pose on event A and compare transforms and curves on event B.
    fn on_event(
        &mut self,
        subject: &dyn IControlRigValidationSubject,
        event_name: &str,
        context: &mut FControlRigValidationContext,
    ) {
        if !self.event_name_a.is_empty() && event_name == self.event_name_a {
            self.captured_pose = subject.pose_elements();
            return;
        }
        if !self.event_name_b.is_empty() && event_name == self.event_name_b {
            let name_a = context.display_name_for_event(&self.event_name_a);
            let name_b = context.display_name_for_event(&self.event_name_b);
            for (key, pose_a, curve_a) in &self.captured_pose {
                match key.element_type {
                    ERigElementType::Control if !self.check_controls => continue,
                    ERigElementType::Bone if !self.check_bones => continue,
                    ERigElementType::Curve => {
                        if !self.check_curves {
                            continue;
                        }
                        if let Some(curve_b) = subject.curve_value(key)
                            && (curve_a - curve_b).abs() > self.curve_precision + 1.0e-6
                        {
                            context.report_for_key(
                                EControlRigValidationSeverity::Warning,
                                key.clone(),
                                format!("Values don't match between {name_a} and {name_b}."),
                            );
                        }
                        continue;
                    }
                    ERigElementType::Control | ERigElementType::Bone => {}
                    _ => continue,
                }
                let Some(pose_b) = subject.global_transform(key) else {
                    continue;
                };
                if !self.transforms_match(pose_a, &pose_b) {
                    context.report_for_key(
                        EControlRigValidationSeverity::Warning,
                        key.clone(),
                        format!("Poses don't match between {name_a} and {name_b}."),
                    );
                    if subject.is_selected(key) {
                        context.draw_interface.draw_axes(
                            FTransform::identity(),
                            *pose_a,
                            50.0,
                            0.0,
                            ERigVMDepthPriority::World,
                            -1.0,
                        );
                        context.draw_interface.draw_axes(
                            FTransform::identity(),
                            pose_b,
                            50.0,
                            0.0,
                            ERigVMDepthPriority::World,
                            -1.0,
                        );
                    }
                }
            }
            return;
        }
        context.report(
            EControlRigValidationSeverity::Info,
            "Numerical validation only works when running 'Backwards and Forwards'",
        );
    }
}
