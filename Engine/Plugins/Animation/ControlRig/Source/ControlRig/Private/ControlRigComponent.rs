use crate::control_rig_asset_reference::FControlRigAssetStrongReference;
use crate::rig_hierarchy::URigHierarchy;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Space in which ControlRigComponent transforms are exchanged matching UE 6 EControlRigComponentSpace.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EControlRigComponentSpace {
    #[default]
    WorldSpace = 0,
    ActorSpace = 1,
    ComponentSpace = 2,
    RigSpace = 3,
    LocalSpace = 4,
    Max = 5,
}

/// Direction of a mapped element binding matching UE 6 EControlRigComponentMapDirection.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EControlRigComponentMapDirection {
    Input = 0,
    #[default]
    Output = 1,
}

/// Single element mapping entry between a scene component and a rig element matching UE 6 FControlRigComponentMappedElement.
#[derive(Debug, Clone, PartialEq)]
pub struct FControlRigComponentMappedElement {
    pub component_name: String,
    pub transform_index: i32,
    pub transform_name: String,
    pub element_type: ERigElementType,
    pub element_name: String,
    pub direction: EControlRigComponentMapDirection,
    pub offset: FTransform,
    pub weight: f32,
    pub space: EControlRigComponentSpace,
    pub element_index: i32,
    pub sub_index: i32,
}

impl Default for FControlRigComponentMappedElement {
    /// Construct a default output bone mapping in world space with unit weight.
    fn default() -> Self {
        Self {
            component_name: String::new(),
            transform_index: -1,
            transform_name: String::new(),
            element_type: ERigElementType::Bone,
            element_name: String::new(),
            direction: EControlRigComponentMapDirection::Output,
            offset: FTransform::identity(),
            weight: 1.0,
            space: EControlRigComponentSpace::WorldSpace,
            element_index: -1,
            sub_index: -1,
        }
    }
}

/// Scene-component-to-element shorthand mapping matching UE 6 FControlRigComponentMappedComponent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FControlRigComponentMappedComponent {
    pub component_name: String,
    pub element_name: String,
    pub element_type: ERigElementType,
    pub direction: EControlRigComponentMapDirection,
}

/// Source-to-target bone name pair matching UE 6 FControlRigComponentMappedBone.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigComponentMappedBone {
    pub source: String,
    pub target: String,
}

/// Source-to-target curve name pair matching UE 6 FControlRigComponentMappedCurve.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigComponentMappedCurve {
    pub source: String,
    pub target: String,
}

/// Skeleton mapping configuration matching UE 6 FControlRigComponentMappedSkeleton.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigComponentMappedSkeleton {
    pub skeletal_mesh_component_name: String,
    pub bones: Vec<FControlRigComponentMappedBone>,
    pub curves: Vec<FControlRigComponentMappedCurve>,
}

/// Scene component hosting a ControlRig instance and mapped elements matching UE 6 UControlRigComponent.
#[derive(Debug, Clone)]
pub struct UControlRigComponent {
    pub control_rig_asset: FControlRigAssetStrongReference,
    pub component_transform: FTransform,
    pub actor_transform: FTransform,
    pub mapped_elements: Vec<FControlRigComponentMappedElement>,
    pub reset_transform_before_tick: bool,
    pub reset_initial_before_construction: bool,
    pub update_rig_on_tick: bool,
    pub update_in_editor: bool,
    pub draw_bones: bool,
    pub show_debug_drawing: bool,
    pub hierarchy: URigHierarchy,
}

impl Default for UControlRigComponent {
    /// Initialize with identity transforms and UE 6 default tick/reset flags.
    fn default() -> Self {
        Self {
            control_rig_asset: FControlRigAssetStrongReference::default(),
            component_transform: FTransform::identity(),
            actor_transform: FTransform::identity(),
            mapped_elements: Vec::new(),
            reset_transform_before_tick: true,
            reset_initial_before_construction: true,
            update_rig_on_tick: true,
            update_in_editor: true,
            draw_bones: true,
            show_debug_drawing: false,
            hierarchy: URigHierarchy::default(),
        }
    }
}

impl UControlRigComponent {
    /// Replace all mapped elements and resolve their cached hierarchy indices.
    pub fn set_mapped_elements(&mut self, elements: Vec<FControlRigComponentMappedElement>) {
        self.mapped_elements = elements;
        self.validate_mapping_data();
    }

    /// Append a mapped element and immediately resolve its hierarchy index.
    pub fn add_mapped_element(&mut self, mut element: FControlRigComponentMappedElement) {
        let key = FRigElementKey::new(element.element_name.clone(), element.element_type);
        element.element_index = self.hierarchy.index_of(&key).map_or(-1, |i| i as i32);
        self.mapped_elements.push(element);
    }

    /// Clear all mapped element entries.
    pub fn clear_mapped_elements(&mut self) {
        self.mapped_elements.clear();
    }

    /// Re-resolve cached hierarchy element indices for all mapped elements.
    pub fn validate_mapping_data(&mut self) {
        for elem in &mut self.mapped_elements {
            let key = FRigElementKey::new(elem.element_name.clone(), elem.element_type);
            elem.element_index = self.hierarchy.index_of(&key).map_or(-1, |i| i as i32);
        }
    }

    /// Convert a rig-space transform into `space` matching UControlRigComponent space conversion.
    pub fn convert_from_rig_space(
        &self,
        rig_transform: FTransform,
        space: EControlRigComponentSpace,
    ) -> FTransform {
        match space {
            EControlRigComponentSpace::WorldSpace => {
                FRigVMFunctionMathTransformOps::mul(&rig_transform, &self.component_transform)
            }
            EControlRigComponentSpace::ActorSpace => {
                let world =
                    FRigVMFunctionMathTransformOps::mul(&rig_transform, &self.component_transform);
                FRigVMFunctionMathTransformOps::make_relative(&world, &self.actor_transform)
            }
            EControlRigComponentSpace::ComponentSpace
            | EControlRigComponentSpace::RigSpace
            | EControlRigComponentSpace::LocalSpace
            | EControlRigComponentSpace::Max => rig_transform,
        }
    }

    /// Convert a transform from `space` into rig/component space.
    pub fn convert_to_rig_space(
        &self,
        transform: FTransform,
        space: EControlRigComponentSpace,
    ) -> FTransform {
        match space {
            EControlRigComponentSpace::WorldSpace => {
                FRigVMFunctionMathTransformOps::make_relative(&transform, &self.component_transform)
            }
            EControlRigComponentSpace::ActorSpace => {
                let world = FRigVMFunctionMathTransformOps::mul(&transform, &self.actor_transform);
                FRigVMFunctionMathTransformOps::make_relative(&world, &self.component_transform)
            }
            EControlRigComponentSpace::ComponentSpace
            | EControlRigComponentSpace::RigSpace
            | EControlRigComponentSpace::LocalSpace
            | EControlRigComponentSpace::Max => transform,
        }
    }

    /// Read a bone transform in `space` from the underlying rig hierarchy.
    pub fn bone_transform(
        &mut self,
        bone_name: &str,
        space: EControlRigComponentSpace,
    ) -> FTransform {
        let key = FRigElementKey::new(bone_name, ERigElementType::Bone);
        let Some(idx) = self.hierarchy.index_of(&key) else {
            return FTransform::identity();
        };
        if space == EControlRigComponentSpace::LocalSpace {
            return self
                .hierarchy
                .get_transform(idx, ERigTransformType::CurrentLocal);
        }
        let global = self
            .hierarchy
            .get_transform(idx, ERigTransformType::CurrentGlobal);
        self.convert_from_rig_space(global, space)
    }

    /// Write a bone transform in `space` into the underlying rig hierarchy.
    pub fn set_bone_transform(
        &mut self,
        bone_name: &str,
        transform: FTransform,
        space: EControlRigComponentSpace,
        propagate_to_children: bool,
    ) -> bool {
        let key = FRigElementKey::new(bone_name, ERigElementType::Bone);
        let Some(idx) = self.hierarchy.index_of(&key) else {
            return false;
        };
        if space == EControlRigComponentSpace::LocalSpace {
            self.hierarchy.set_transform(
                idx,
                transform,
                ERigTransformType::CurrentLocal,
                propagate_to_children,
            );
            return true;
        }
        let rig_xf = self.convert_to_rig_space(transform, space);
        self.hierarchy.set_transform(
            idx,
            rig_xf,
            ERigTransformType::CurrentGlobal,
            propagate_to_children,
        );
        true
    }
}
