use crate::control_rig_gizmo_library::UControlRigShapeLibrary;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use rig_vm::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::FTransform;

/// Creation parameters for a viewport control shape actor matching UE 6 FControlShapeActorCreationParam.
#[derive(Debug, Clone, PartialEq)]
pub struct FControlShapeActorCreationParam {
    pub control_rig_index: i32,
    pub control_name: String,
    pub shape_name: String,
    pub spawn_transform: FTransform,
    pub shape_transform: FTransform,
    pub mesh_transform: FTransform,
    pub material_path: String,
    pub color_parameter_name: String,
    pub color: FRigVMLinearColor,
    pub selectable: bool,
    pub hovered_parameter_name: String,
    pub hovered_color_parameter_name: String,
    pub hovered_color: FRigVMLinearColor,
}

impl Default for FControlShapeActorCreationParam {
    /// Initialize default creation parameters matching UE 6 defaults.
    fn default() -> Self {
        Self {
            control_rig_index: -1,
            control_name: String::new(),
            shape_name: String::new(),
            spawn_transform: FTransform::identity(),
            shape_transform: FTransform::identity(),
            mesh_transform: FTransform::identity(),
            material_path: String::new(),
            color_parameter_name: String::new(),
            color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            selectable: true,
            hovered_parameter_name: String::new(),
            hovered_color_parameter_name: String::new(),
            hovered_color: FRigVMLinearColor::new(1.0, 1.0, 0.0, 0.25),
        }
    }
}

/// Proxy component update state matching UE 6 EProxyUpdateType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EProxyUpdateType {
    #[default]
    None,
    Created,
    Modified,
    Removed,
}

/// Viewport shape actor representing a single ControlRig control matching UE 6 AControlRigShapeActor.
#[derive(Debug, Clone, PartialEq)]
pub struct AControlRigShapeActor {
    pub control_rig_index: u32,
    pub control_name: String,
    pub shape_name: String,
    pub color_parameter_name: String,
    pub override_color: FRigVMLinearColor,
    pub hovered_color: FRigVMLinearColor,
    pub offset_transform: FTransform,
    pub global_transform: FTransform,
    pub shape_relative_transform: FTransform,
    pub selectable: bool,
    pub selected: bool,
    pub hovered: bool,
    pub manipulating: bool,
}

impl Default for AControlRigShapeActor {
    /// Construct a default selectable control shape actor at identity transform.
    fn default() -> Self {
        Self {
            control_rig_index: 0,
            control_name: String::new(),
            shape_name: "Default".to_string(),
            color_parameter_name: "Color".to_string(),
            override_color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            hovered_color: FRigVMLinearColor::new(1.0, 1.0, 0.0, 0.25),
            offset_transform: FTransform::identity(),
            global_transform: FTransform::identity(),
            shape_relative_transform: FTransform::identity(),
            selectable: true,
            selected: false,
            hovered: false,
            manipulating: false,
        }
    }
}

impl AControlRigShapeActor {
    /// Construct a shape actor initialized from creation parameters.
    pub fn from_params(param: &FControlShapeActorCreationParam) -> Self {
        let mut actor = Self {
            control_rig_index: param.control_rig_index.max(0) as u32,
            control_name: param.control_name.clone(),
            shape_name: param.shape_name.clone(),
            color_parameter_name: param.color_parameter_name.clone(),
            override_color: param.color,
            hovered_color: param.hovered_color,
            global_transform: param.spawn_transform,
            selectable: param.selectable,
            ..Self::default()
        };
        actor.set_shape_relative_transform(&param.mesh_transform, &param.shape_transform);
        actor
    }

    /// Return the control element key represented by this shape actor.
    pub fn element_key(&self) -> FRigElementKey {
        FRigElementKey::new(self.control_name.clone(), ERigElementType::Control)
    }

    /// Compose the shape relative transform using UE 6's non-uniform scale helper.
    pub fn set_shape_relative_transform(
        &mut self,
        mesh_transform: &FTransform,
        shape_transform: &FTransform,
    ) {
        self.shape_relative_transform =
            UControlRigShapeLibrary::compose_shape_transform(mesh_transform, shape_transform);
    }

    /// Update selection flag and return whether the state changed.
    pub fn set_selected(&mut self, selected: bool) -> bool {
        if self.selected != selected {
            self.selected = selected;
            return true;
        }
        false
    }

    /// Update hover flag and return whether the state changed.
    pub fn set_hovered(&mut self, hovered: bool) -> bool {
        if self.hovered != hovered {
            self.hovered = hovered;
            return true;
        }
        false
    }
}
