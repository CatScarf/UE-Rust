use crate::rig_vm_function::ERigVMPinDirection;
use crate::rig_vm_registry::FRigVMRegistryNoLock;
use crate::rig_vm_template::{
    ERigVMTemplateTypeCategory, FRigVMTemplateArgument, FRigVMTemplateTypeMap,
};
use crate::rig_vm_type_utils::{
    ERigVMTypeObjectKind, RIG_VM_TYPE_INDEX_NONE, TRigVMTypeIndex, is_uclass_type, is_uobject_type,
};

/// Lightweight object/class handle checked by FRigVMDispatchCastObject.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMObjectCastValue {
    pub object_id: u64,
    pub class_hierarchy: Vec<String>,
    pub represented_class_hierarchy: Option<Vec<String>>,
}

impl FRigVMObjectCastValue {
    /// Return true when this object's class derives from target_class.
    pub fn is_child_of(&self, target_class: &str) -> bool {
        self.class_hierarchy.iter().any(|c| c == target_class)
    }

    /// Return true when this value is a UClass deriving from meta_class.
    pub fn represented_class_is_child_of(&self, meta_class: &str) -> bool {
        self.represented_class_hierarchy
            .as_ref()
            .is_some_and(|chain| chain.iter().any(|c| c == meta_class))
    }
}

/// Object/class cast dispatch matching UE 6 FRigVMDispatch_CastObject.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchCastObject;

impl FRigVMDispatchCastObject {
    pub const VALUE_NAME: &str = "Value";
    pub const RESULT_NAME: &str = "Result";

    /// Return true only for non-array plain UObject/UClass types supported by CastObject.
    pub fn is_plain_object_type(
        type_index: TRigVMTypeIndex,
        registry: &FRigVMRegistryNoLock,
    ) -> bool {
        if registry.is_array_type(type_index) {
            return false;
        }
        let Some(arg_type) = registry.get_type(type_index) else {
            return false;
        };
        let is_class_obj = arg_type
            .cpp_type_object
            .as_ref()
            .is_some_and(|obj| obj.kind == ERigVMTypeObjectKind::Class);
        if !is_class_obj {
            return false;
        }
        is_uobject_type(&arg_type.cpp_type) || is_uclass_type(&arg_type.cpp_type)
    }

    /// Build Value and Result argument descriptors for SingleObjectValue.
    pub fn get_argument_infos() -> Vec<FRigVMTemplateArgument> {
        vec![
            FRigVMTemplateArgument::from_categories(
                Self::VALUE_NAME,
                ERigVMPinDirection::Input,
                vec![ERigVMTemplateTypeCategory::SingleObjectValue],
            ),
            FRigVMTemplateArgument::from_categories(
                Self::RESULT_NAME,
                ERigVMPinDirection::Output,
                vec![ERigVMTemplateTypeCategory::SingleObjectValue],
            ),
        ]
    }

    /// Generate all plain object/class cast permutations matching UE 6 GetPermutationsFromArgumentType.
    pub fn get_permutations_from_argument_type(
        argument_name: &str,
        type_index: TRigVMTypeIndex,
        registry: &FRigVMRegistryNoLock,
    ) -> Vec<FRigVMTemplateTypeMap> {
        if !Self::is_plain_object_type(type_index, registry) {
            return Vec::new();
        }
        let object_types =
            registry.get_types_for_category(ERigVMTemplateTypeCategory::SingleObjectValue);
        let mut permutations = Vec::new();
        for &other_type in object_types {
            if !Self::is_plain_object_type(other_type, registry) {
                continue;
            }
            let mut map = FRigVMTemplateTypeMap::new();
            if argument_name == Self::VALUE_NAME {
                map.insert(Self::VALUE_NAME.to_string(), type_index);
                map.insert(Self::RESULT_NAME.to_string(), other_type);
                permutations.push(map);
            } else if argument_name == Self::RESULT_NAME {
                map.insert(Self::VALUE_NAME.to_string(), other_type);
                map.insert(Self::RESULT_NAME.to_string(), type_index);
                permutations.push(map);
            }
        }
        permutations
    }

    /// Format editor title "Cast to <ClassName>" when both sides are resolved.
    pub fn get_node_title(
        types: &FRigVMTemplateTypeMap,
        registry: &FRigVMRegistryNoLock,
    ) -> String {
        let Some(&value_idx) = types.get(Self::VALUE_NAME) else {
            return "Cast".to_string();
        };
        let Some(&result_idx) = types.get(Self::RESULT_NAME) else {
            return "Cast".to_string();
        };
        if value_idx == RIG_VM_TYPE_INDEX_NONE
            || result_idx == RIG_VM_TYPE_INDEX_NONE
            || registry.is_wild_card_type(value_idx)
            || registry.is_wild_card_type(result_idx)
        {
            return "Cast".to_string();
        }
        if let (Some(vt), Some(rt)) = (registry.get_type(value_idx), registry.get_type(result_idx))
            && let (Some(_), Some(ro)) = (&vt.cpp_type_object, &rt.cpp_type_object)
        {
            return format!("Cast to {}", ro.name);
        }
        "Cast".to_string()
    }

    /// Execute object/class cast checking target property class and optional TSubclassOf meta_class.
    pub fn execute(
        value: Option<&FRigVMObjectCastValue>,
        target_property_class: &str,
        target_meta_class: Option<&str>,
    ) -> Option<FRigVMObjectCastValue> {
        let obj = value?;
        let mut accepts = obj.is_child_of(target_property_class);
        if accepts && let Some(meta_class) = target_meta_class {
            accepts = obj.represented_class_is_child_of(meta_class);
        }
        if accepts { Some(obj.clone()) } else { None }
    }
}
