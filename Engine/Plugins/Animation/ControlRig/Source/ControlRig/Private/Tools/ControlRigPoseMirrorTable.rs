use crate::control_rig_pose_mirror_settings::UControlRigPoseMirrorSettings;
use crate::mirror_calculator::{FMirrorCalculator, FMirrorItem};
use rig_vm::rig_vm_function_math_quaternion::{quat_from_ue_euler, quat_to_ue_euler};
use rig_vm::rig_vm_math_library::FRigVMMirrorSettings;
use std::collections::BTreeMap;
use ue_core::transform::FTransform;

/// Name find/replace rule matching UE 6 EMirrorFindReplaceMethod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EMirrorFindReplaceMethod {
    Prefix,
    Suffix,
    RegularExpression,
}

/// Mirror name substitution expression matching UE 6 FMirrorFindReplaceExpression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FMirrorFindReplaceExpression {
    pub find_expression: String,
    pub replace_expression: String,
    pub method: EMirrorFindReplaceMethod,
}

/// Mirror evaluation parameters matching UE 6 FControlRigPoseMirrorContext.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FControlRigPoseMirrorContext {
    pub do_local: bool,
    pub is_matched: bool,
    pub translation_factor: [f64; 3],
    pub rotation_factor: [f64; 3],
}

impl Default for FControlRigPoseMirrorContext {
    /// Construct a default local mirror context with unit factors.
    fn default() -> Self {
        Self {
            do_local: true,
            is_matched: false,
            translation_factor: [1.0; 3],
            rotation_factor: [1.0; 3],
        }
    }
}

/// Control pose mirror lookup and transform mirroring table matching UE 6 FControlRigPoseMirrorTable.
#[derive(Debug, Default, Clone)]
pub struct FControlRigPoseMirrorTable {
    matched_controls: BTreeMap<String, String>,
}

impl FControlRigPoseMirrorTable {
    /// Apply prefix/suffix/substring find-replace expressions to derive a mirrored control name.
    pub fn get_mirror_string(
        name: &str,
        expressions: &[FMirrorFindReplaceExpression],
    ) -> Option<String> {
        for expr in expressions {
            match expr.method {
                EMirrorFindReplaceMethod::Prefix => {
                    if let Some(rest) = name.strip_prefix(&expr.find_expression) {
                        return Some(format!("{}{rest}", expr.replace_expression));
                    }
                }
                EMirrorFindReplaceMethod::Suffix => {
                    if let Some(stem) = name.strip_suffix(&expr.find_expression) {
                        return Some(format!("{stem}{}", expr.replace_expression));
                    }
                }
                EMirrorFindReplaceMethod::RegularExpression => {
                    if !expr.find_expression.is_empty() && name.contains(&expr.find_expression) {
                        return Some(name.replacen(
                            &expr.find_expression,
                            &expr.replace_expression,
                            1,
                        ));
                    }
                }
            }
        }
        None
    }

    /// Clear cached mirror pairs.
    pub fn reset(&mut self) {
        self.matched_controls.clear();
    }

    /// Populate left/right mirror pairs from naming rules first, then geometric symmetry.
    pub fn build_from_controls(
        &mut self,
        controls: &[(String, [f64; 3])],
        expressions: &[FMirrorFindReplaceExpression],
        settings: &UControlRigPoseMirrorSettings,
    ) {
        self.matched_controls.clear();
        for (name, _) in controls {
            if let Some(mirrored) = Self::get_mirror_string(name, expressions)
                && !mirrored.is_empty()
                && mirrored != *name
            {
                self.matched_controls.insert(mirrored, name.clone());
            }
        }
        let items: Vec<FMirrorItem> = controls
            .iter()
            .enumerate()
            .map(|(i, (_, loc))| FMirrorItem::new(i as u64, *loc))
            .collect();
        let results = FMirrorCalculator.find_mirrored_items(
            &items,
            settings.mirror_axis,
            0.0,
            settings.mirror_match_tolerance,
        );
        for (src, dst) in results.mirrored_items {
            let src_name = &controls[src].0;
            let dst_name = &controls[dst].0;
            self.matched_controls
                .entry(src_name.clone())
                .or_insert_with(|| dst_name.clone());
        }
    }

    /// Return true when `control_name` has a mirrored counterpart in the table.
    pub fn is_matched(&self, control_name: &str) -> bool {
        self.matched_controls.contains_key(control_name)
    }

    /// Return the mirrored counterpart name if matched.
    pub fn matched_name(&self, control_name: &str) -> Option<&str> {
        self.matched_controls.get(control_name).map(String::as_str)
    }

    /// Compute mirrored global and local transforms matching UE 6 GetMirrorTransform.
    pub fn get_mirror_transform(
        global_transform: &FTransform,
        local_transform: &FTransform,
        context: &FControlRigPoseMirrorContext,
        settings: &UControlRigPoseMirrorSettings,
    ) -> (FTransform, FTransform) {
        let mut out_global = *global_transform;
        let mut out_local = *local_transform;
        if !context.is_matched {
            let mirror = FRigVMMirrorSettings {
                mirror_axis: settings.mirror_axis,
                axis_to_flip: settings.axis_to_flip,
                ..FRigVMMirrorSettings::default()
            };
            let mg = mirror.mirror_transform(global_transform);
            out_global.translation = mg.translation;
            out_global.rotation = mg.rotation;
            let ml = mirror.mirror_transform(local_transform);
            out_local.translation = ml.translation;
            out_local.rotation = ml.rotation;
        } else {
            let trans_non_unit = context
                .translation_factor
                .iter()
                .any(|v| (v - 1.0).abs() > 1.0e-4);
            if trans_non_unit {
                for i in 0..3 {
                    out_global.translation[i] *= context.translation_factor[i];
                    out_local.translation[i] *= context.translation_factor[i];
                }
            }
            let rot_non_unit = context
                .rotation_factor
                .iter()
                .any(|v| (v - 1.0).abs() > 1.0e-4);
            if rot_non_unit {
                let mut ge = quat_to_ue_euler(global_transform.rotation);
                let mut le = quat_to_ue_euler(local_transform.rotation);
                for i in 0..3 {
                    ge[i] *= context.rotation_factor[i];
                    le[i] *= context.rotation_factor[i];
                }
                out_global.rotation = quat_from_ue_euler(ge);
                out_local.rotation = quat_from_ue_euler(le);
            }
        }
        (out_global, out_local)
    }
}
