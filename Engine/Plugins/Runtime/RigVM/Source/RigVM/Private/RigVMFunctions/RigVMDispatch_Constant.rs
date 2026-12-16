use crate::FRigVMValue;
use crate::rig_vm_function::ERigVMPinDirection;
use crate::rig_vm_registry::FRigVMRegistryNoLock;
use crate::rig_vm_struct::FRigVMStructMeta;
use crate::rig_vm_template::{
    ERigVMTemplateTypeCategory, FRigVMTemplateArgument, FRigVMTemplateTypeMap,
};
use crate::rig_vm_type_utils::{RIG_VM_TYPE_INDEX_NONE, TRigVMTypeIndex};

/// Constant value dispatch factory matching UE 6 FRigVMDispatch_Constant.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchConstant;

impl FRigVMDispatchConstant {
    pub const VALUE_NAME: &str = "Value";

    /// Build the single IO Value argument descriptor.
    pub fn get_argument_infos() -> Vec<FRigVMTemplateArgument> {
        vec![FRigVMTemplateArgument::from_categories(
            Self::VALUE_NAME,
            ERigVMPinDirection::IO,
            vec![
                ERigVMTemplateTypeCategory::SingleAnyValue,
                ERigVMTemplateTypeCategory::ArrayAnyValue,
            ],
        )]
    }

    /// Map a newly bound argument type to the Value pin.
    pub fn on_new_argument_type(type_index: TRigVMTypeIndex) -> FRigVMTemplateTypeMap {
        let mut map = FRigVMTemplateTypeMap::new();
        map.insert(Self::VALUE_NAME.to_string(), type_index);
        map
    }

    /// Format the editor node title including the resolved constant type name.
    pub fn get_node_title(
        types: &FRigVMTemplateTypeMap,
        registry: &FRigVMRegistryNoLock,
    ) -> String {
        let base = "Constant";
        let Some(&type_index) = types.get(Self::VALUE_NAME) else {
            return base.to_string();
        };
        if type_index == RIG_VM_TYPE_INDEX_NONE || registry.is_wild_card_type(type_index) {
            return base.to_string();
        }
        let Some(arg_type) = registry.get_type(type_index) else {
            return base.to_string();
        };
        if let Some(obj) = &arg_type.cpp_type_object {
            return format!("{base} {}", obj.name);
        }
        format!("{base} {}", arg_type.cpp_type)
    }

    /// Return metadata for a constant pin, marking Value as Constant=True.
    pub fn get_argument_meta_data(argument_name: &str, meta_data_key: &str) -> &'static str {
        if argument_name == Self::VALUE_NAME && meta_data_key == FRigVMStructMeta::CONSTANT {
            return "True";
        }
        ""
    }

    /// Execute constant dispatch as a pass-through no-op matching UE 6.
    pub fn execute(value: &FRigVMValue) -> FRigVMValue {
        value.clone()
    }
}
