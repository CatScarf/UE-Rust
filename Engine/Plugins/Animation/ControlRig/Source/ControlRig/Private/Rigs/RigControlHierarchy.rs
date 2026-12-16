use crate::rig_hierarchy_defines as defs;
use crate::rig_hierarchy_defines::{ERigControlType, FRigControlValue, FRigElementKey};
use rig_vm::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::FTransform;

/// Legacy control element record matching UE 6 FRigControl.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigControl {
    pub name: String,
    pub index: i32,
    pub control_type: ERigControlType,
    pub display_name: String,
    pub parent_name: String,
    pub parent_index: i32,
    pub space_name: String,
    pub space_index: i32,
    pub offset_transform: FTransform,
    pub initial_value: FRigControlValue,
    pub value: FRigControlValue,
    pub primary_axis: defs::ERigControlAxis,
    pub is_curve: bool,
    pub animatable: bool,
    pub limit_translation: bool,
    pub limit_rotation: bool,
    pub limit_scale: bool,
    pub draw_limits: bool,
    pub minimum_value: FRigControlValue,
    pub maximum_value: FRigControlValue,
    pub gizmo_enabled: bool,
    pub gizmo_visible: bool,
    pub gizmo_name: String,
    pub gizmo_transform: FTransform,
    pub gizmo_color: FRigVMLinearColor,
    pub dependents: Vec<i32>,
    pub is_transient_control: bool,
}

impl Default for FRigControl {
    /// Construct a default animatable transform control matching UE 6 FRigControl defaults.
    fn default() -> Self {
        Self {
            name: String::new(),
            index: -1,
            control_type: ERigControlType::Transform,
            display_name: String::new(),
            parent_name: String::new(),
            parent_index: -1,
            space_name: String::new(),
            space_index: -1,
            offset_transform: FTransform::identity(),
            initial_value: FRigControlValue::default(),
            value: FRigControlValue::default(),
            primary_axis: defs::ERigControlAxis::X,
            is_curve: false,
            animatable: true,
            limit_translation: false,
            limit_rotation: false,
            limit_scale: false,
            draw_limits: true,
            minimum_value: FRigControlValue::default(),
            maximum_value: FRigControlValue::default(),
            gizmo_enabled: true,
            gizmo_visible: true,
            gizmo_name: "Gizmo".to_string(),
            gizmo_transform: FTransform::identity(),
            gizmo_color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            dependents: Vec::new(),
            is_transient_control: false,
        }
    }
}

impl FRigControl {
    /// Return the display name override or fall back to the control's name.
    pub fn display_name(&self) -> &str {
        if self.display_name.is_empty() {
            &self.name
        } else {
            &self.display_name
        }
    }

    /// Return the control's element key.
    pub fn element_key(&self) -> FRigElementKey {
        FRigElementKey::new(self.name.clone(), defs::ERigElementType::Control)
    }

    /// Borrow one of the four value slots (Current, Initial, Minimum, Maximum).
    pub fn value_slot(&self, slot: defs::ERigControlValueType) -> &FRigControlValue {
        match slot {
            defs::ERigControlValueType::Initial => &self.initial_value,
            defs::ERigControlValueType::Minimum => &self.minimum_value,
            defs::ERigControlValueType::Maximum => &self.maximum_value,
            defs::ERigControlValueType::Current => &self.value,
        }
    }

    /// Clamp `value` using enabled translation/rotation/scale limit flags.
    pub fn apply_limits(&self, value: &mut FRigControlValue) {
        let enabled = self.limit_translation || self.limit_rotation || self.limit_scale;
        if !enabled {
            return;
        }
        let limits = [defs::FRigControlLimitEnabled::new(true, true); 3];
        value.apply_limits(
            &limits,
            self.control_type,
            &self.minimum_value,
            &self.maximum_value,
        );
    }
}

/// Legacy control hierarchy container matching UE 6 FRigControlHierarchy.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigControlHierarchy {
    pub controls: Vec<FRigControl>,
}

impl FRigControlHierarchy {
    /// Append a control entry and wire its parent index if present.
    pub fn add(&mut self, mut control: FRigControl) -> usize {
        let idx = self.controls.len();
        let parent_index = self
            .controls
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(&control.parent_name))
            .map_or(-1, |i| i as i32);
        control.index = idx as i32;
        control.parent_index = parent_index;
        if parent_index >= 0 {
            self.controls[parent_index as usize]
                .dependents
                .push(idx as i32);
        }
        self.controls.push(control);
        idx
    }

    /// Look up a control index by case-insensitive name.
    pub fn find_index(&self, name: &str) -> Option<usize> {
        self.controls
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(name))
    }
}
