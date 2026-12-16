use crate::rig_hierarchy::URigHierarchy;
use crate::rig_hierarchy_controller::URigHierarchyController;
use crate::rig_hierarchy_defines::{
    ERigBoneType, ERigControlType, ERigElementType, FRigControlValue, FRigElementKey,
};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_hierarchy_elements::FRigControlSettings;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Per-bone active toggle matching UE 6 FFKBoneCheckInfo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FFKBoneCheckInfo {
    pub bone_name: String,
    pub bone_id: i32,
    pub active: bool,
}

/// FK ControlRig apply mode matching UE 6 EControlRigFKRigExecuteMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EControlRigFKRigExecuteMode {
    #[default]
    Replace,
    Additive,
    Direct,
    Max,
}

/// Selective element generation flags matching UE 6 UFKControlRig::FRigElementInitializationOptions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FFKRigElementInitializationOptions {
    pub import_bones: bool,
    pub import_curve_elements: bool,
    pub generate_bone_controls: bool,
    pub generate_curve_controls: bool,
    pub import_curves: bool,
    pub bone_names: Vec<String>,
    pub curve_names: Vec<String>,
}

impl Default for FFKRigElementInitializationOptions {
    /// Enable all bone/curve import and control generation steps by default.
    fn default() -> Self {
        Self {
            import_bones: true,
            import_curve_elements: true,
            generate_bone_controls: true,
            generate_curve_controls: true,
            import_curves: true,
            bone_names: Vec::new(),
            curve_names: Vec::new(),
        }
    }
}

/// Override/additive FK ControlRig matching UE 6 UFKControlRig.
#[derive(Debug, Clone)]
pub struct UFKControlRig {
    pub hierarchy: URigHierarchy,
    pub controller: URigHierarchyController,
    pub is_control_active: Vec<bool>,
    pub apply_mode: EControlRigFKRigExecuteMode,
    pub cached_toggle_apply_mode: EControlRigFKRigExecuteMode,
    pub initialization_options: FFKRigElementInitializationOptions,
    bone_control_pairs: Vec<(FRigElementKey, FRigElementKey)>,
}

impl Default for UFKControlRig {
    /// Construct an FK ControlRig in Replace mode with default initialization options.
    fn default() -> Self {
        Self {
            hierarchy: URigHierarchy::default(),
            controller: URigHierarchyController::default(),
            is_control_active: Vec::new(),
            apply_mode: EControlRigFKRigExecuteMode::Replace,
            cached_toggle_apply_mode: EControlRigFKRigExecuteMode::Additive,
            initialization_options: FFKRigElementInitializationOptions::default(),
            bone_control_pairs: Vec::new(),
        }
    }
}

impl UFKControlRig {
    /// Derive the FK control name from an element name and type (`<Name>_CONTROL` / `<Name>_CURVE_CONTROL`).
    pub fn control_name(name: &str, element_type: ERigElementType) -> String {
        match element_type {
            ERigElementType::Curve => format!("{name}_CURVE_CONTROL"),
            _ => format!("{name}_CONTROL"),
        }
    }

    /// Derive the target bone or curve name driven by an FK control name.
    pub fn control_target_name(control_name: &str, element_type: ERigElementType) -> String {
        match element_type {
            ERigElementType::Curve => control_name
                .strip_suffix("_CURVE_CONTROL")
                .unwrap_or(control_name)
                .to_string(),
            _ => control_name
                .strip_suffix("_CONTROL")
                .unwrap_or(control_name)
                .to_string(),
        }
    }

    /// Return true when this FK rig runs in additive mode.
    pub fn is_additive(&self) -> bool {
        self.apply_mode == EControlRigFKRigExecuteMode::Additive
    }

    /// Switch execute mode while remembering the previous mode for toggling.
    pub fn set_apply_mode(&mut self, mode: EControlRigFKRigExecuteMode) {
        if self.apply_mode != mode {
            self.cached_toggle_apply_mode = self.apply_mode;
            self.apply_mode = mode;
        }
    }

    /// Toggle between Replace and the cached alternate mode (Additive by default).
    pub fn toggle_apply_mode(&mut self) {
        let next = self.cached_toggle_apply_mode;
        self.set_apply_mode(next);
    }

    /// Build bones, curves, and matching FK controls according to `initialization_options`.
    pub fn create_rig_elements(
        &mut self,
        bones: &[(String, Option<String>, FTransform)],
        curves: &[String],
    ) {
        self.hierarchy.reset();
        self.bone_control_pairs.clear();
        self.is_control_active.clear();

        if self.initialization_options.import_bones {
            for (name, parent, local_xf) in bones {
                let parent_key = parent
                    .as_ref()
                    .map(|p| FRigElementKey::new(p.clone(), ERigElementType::Bone));
                let bone_key = self.controller.add_bone(
                    &mut self.hierarchy,
                    name,
                    parent_key.as_ref(),
                    *local_xf,
                    false,
                    ERigBoneType::Imported,
                );
                let allow_ctrl = self.initialization_options.generate_bone_controls
                    && (self.initialization_options.bone_names.is_empty()
                        || self
                            .initialization_options
                            .bone_names
                            .iter()
                            .any(|n| n.eq_ignore_ascii_case(name)));
                if allow_ctrl {
                    let ctrl_parent = parent.as_ref().map(|p| {
                        FRigElementKey::new(
                            Self::control_name(p, ERigElementType::Bone),
                            ERigElementType::Control,
                        )
                    });
                    let settings = FRigControlSettings {
                        control_type: ERigControlType::EulerTransform,
                        ..FRigControlSettings::default()
                    };
                    let ctrl_key = self.controller.add_control(
                        &mut self.hierarchy,
                        &Self::control_name(name, ERigElementType::Bone),
                        ctrl_parent.as_ref(),
                        settings,
                        FRigControlValue::Transform(*local_xf),
                        *local_xf,
                        FTransform::identity(),
                    );
                    self.bone_control_pairs.push((bone_key, ctrl_key));
                    self.is_control_active.push(true);
                }
            }
        }

        if self.initialization_options.import_curve_elements {
            let source_curves = if self.initialization_options.import_curves {
                curves
            } else {
                &self.initialization_options.curve_names
            };
            for curve_name in source_curves {
                self.controller
                    .add_curve(&mut self.hierarchy, curve_name, 0.0);
                if self.initialization_options.generate_curve_controls {
                    let settings = FRigControlSettings {
                        control_type: ERigControlType::Float,
                        is_curve: true,
                        ..FRigControlSettings::default()
                    };
                    self.controller.add_control(
                        &mut self.hierarchy,
                        &Self::control_name(curve_name, ERigElementType::Curve),
                        None,
                        settings,
                        FRigControlValue::Float(0.0),
                        FTransform::identity(),
                        FTransform::identity(),
                    );
                    self.is_control_active.push(true);
                }
            }
        }
    }

    /// Apply active FK controls to their target bones in Replace, Additive, or Direct mode.
    pub fn execute_forward_solve(&mut self) -> bool {
        for (pair_idx, (bone_key, ctrl_key)) in self.bone_control_pairs.iter().enumerate() {
            if !self
                .is_control_active
                .get(pair_idx)
                .copied()
                .unwrap_or(false)
            {
                continue;
            }
            let (Some(bone_idx), Some(ctrl_idx)) = (
                self.hierarchy.index_of(bone_key),
                self.hierarchy.index_of(ctrl_key),
            ) else {
                continue;
            };
            let ctrl_local = self
                .hierarchy
                .get_transform(ctrl_idx, ERigTransformType::CurrentLocal);
            let target_local = match self.apply_mode {
                EControlRigFKRigExecuteMode::Additive => {
                    let bone_local = self
                        .hierarchy
                        .get_transform(bone_idx, ERigTransformType::CurrentLocal);
                    FRigVMFunctionMathTransformOps::mul(&ctrl_local, &bone_local)
                }
                EControlRigFKRigExecuteMode::Replace
                | EControlRigFKRigExecuteMode::Direct
                | EControlRigFKRigExecuteMode::Max => ctrl_local,
            };
            self.hierarchy.set_transform(
                bone_idx,
                target_local,
                ERigTransformType::CurrentLocal,
                true,
            );
        }
        true
    }

    /// Return whether the control at `index` is active.
    pub fn control_active(&self, index: usize) -> bool {
        self.is_control_active.get(index).copied().unwrap_or(false)
    }

    /// Enable or disable the control at `index`.
    pub fn set_control_active(&mut self, index: usize, active: bool) {
        if let Some(slot) = self.is_control_active.get_mut(index) {
            *slot = active;
        }
    }
}
