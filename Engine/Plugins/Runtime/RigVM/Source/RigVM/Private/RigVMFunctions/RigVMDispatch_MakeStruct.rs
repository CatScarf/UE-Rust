use crate::FRigVMValue;
use crate::rig_vm_function::ERigVMPinDirection;
use crate::rig_vm_registry::FRigVMRegistryNoLock;
use crate::rig_vm_template::{
    ERigVMTemplateTypeCategory, FRigVMTemplateArgument, FRigVMTemplateTypeMap,
};
use crate::rig_vm_type_utils::{ERigVMTypeObjectKind, RIG_VM_TYPE_INDEX_NONE, TRigVMTypeIndex};

/// Struct composition dispatch matching UE 6 FRigVMDispatch_MakeStruct.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchMakeStruct;

impl FRigVMDispatchMakeStruct {
    pub const ELEMENTS_NAME: &str = "Elements";
    pub const STRUCT_NAME: &str = "Struct";
    pub const SHOW_ONLY_SUB_PINS_META: &str = "ShowOnlySubPins";
    pub const HIDE_SUB_PINS_META: &str = "HideSubPins";

    /// Build Elements (Input) and Struct (Output) single-script-struct arguments.
    pub fn get_argument_infos() -> Vec<FRigVMTemplateArgument> {
        let cats = vec![ERigVMTemplateTypeCategory::SingleScriptStructValue];
        vec![
            FRigVMTemplateArgument::from_categories(
                Self::ELEMENTS_NAME,
                ERigVMPinDirection::Input,
                cats.clone(),
            ),
            FRigVMTemplateArgument::from_categories(
                Self::STRUCT_NAME,
                ERigVMPinDirection::Output,
                cats,
            ),
        ]
    }

    /// Bind both Elements and Struct to the resolved struct type index.
    pub fn on_new_argument_type(type_index: TRigVMTypeIndex) -> FRigVMTemplateTypeMap {
        let mut map = FRigVMTemplateTypeMap::new();
        map.insert(Self::ELEMENTS_NAME.to_string(), type_index);
        map.insert(Self::STRUCT_NAME.to_string(), type_index);
        map
    }

    /// Format editor title "Make <StructName>" for resolved struct types.
    pub fn get_node_title(
        types: &FRigVMTemplateTypeMap,
        registry: &FRigVMRegistryNoLock,
    ) -> String {
        format_struct_title("Make", types, registry)
    }

    /// Return ShowOnlySubPins / HideSubPins pin metadata matching UE 6.
    pub fn get_argument_meta_data(argument_name: &str, meta_data_key: &str) -> &'static str {
        if argument_name == Self::ELEMENTS_NAME && meta_data_key == Self::SHOW_ONLY_SUB_PINS_META {
            return "True";
        }
        if argument_name == Self::STRUCT_NAME && meta_data_key == Self::HIDE_SUB_PINS_META {
            return "True";
        }
        ""
    }

    /// Build comma-separated Make<Struct> search keywords from registered script structs.
    pub fn get_keywords(registry: &FRigVMRegistryNoLock) -> String {
        build_struct_keywords("Make", registry)
    }

    /// Copy struct elements into the output struct value.
    pub fn execute(elements: &FRigVMValue) -> FRigVMValue {
        elements.clone()
    }
}

/// Struct decomposition dispatch matching UE 6 FRigVMDispatch_BreakStruct.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchBreakStruct;

impl FRigVMDispatchBreakStruct {
    /// Build Struct (Input) and Elements (Output) single-script-struct arguments.
    pub fn get_argument_infos() -> Vec<FRigVMTemplateArgument> {
        let cats = vec![ERigVMTemplateTypeCategory::SingleScriptStructValue];
        vec![
            FRigVMTemplateArgument::from_categories(
                FRigVMDispatchMakeStruct::STRUCT_NAME,
                ERigVMPinDirection::Input,
                cats.clone(),
            ),
            FRigVMTemplateArgument::from_categories(
                FRigVMDispatchMakeStruct::ELEMENTS_NAME,
                ERigVMPinDirection::Output,
                cats,
            ),
        ]
    }

    /// Format editor title "Break <StructName>" for resolved struct types.
    pub fn get_node_title(
        types: &FRigVMTemplateTypeMap,
        registry: &FRigVMRegistryNoLock,
    ) -> String {
        format_struct_title("Break", types, registry)
    }

    /// Build comma-separated Break<Struct> search keywords from registered script structs.
    pub fn get_keywords(registry: &FRigVMRegistryNoLock) -> String {
        build_struct_keywords("Break", registry)
    }

    /// Copy struct fields into the decomposed Elements value.
    pub fn execute(struct_value: &FRigVMValue) -> FRigVMValue {
        struct_value.clone()
    }
}

/// Format "<Prefix> <StructName>" when the Struct pin resolves to a script struct.
fn format_struct_title(
    prefix: &str,
    types: &FRigVMTemplateTypeMap,
    registry: &FRigVMRegistryNoLock,
) -> String {
    let Some(&struct_idx) = types.get(FRigVMDispatchMakeStruct::STRUCT_NAME) else {
        return prefix.to_string();
    };
    if struct_idx == RIG_VM_TYPE_INDEX_NONE || registry.is_wild_card_type(struct_idx) {
        return prefix.to_string();
    }
    if let Some(arg_type) = registry.get_type(struct_idx)
        && let Some(obj) = &arg_type.cpp_type_object
        && matches!(
            obj.kind,
            ERigVMTypeObjectKind::ScriptStruct | ERigVMTypeObjectKind::UserDefinedStruct
        )
    {
        return format!("{prefix} {}", obj.name);
    }
    prefix.to_string()
}

/// Build comma-prefixed "<Prefix><StructName>" keywords for all registered structs.
fn build_struct_keywords(prefix: &str, registry: &FRigVMRegistryNoLock) -> String {
    let mut keywords = prefix.to_string();
    let indices =
        registry.get_types_for_category(ERigVMTemplateTypeCategory::SingleScriptStructValue);
    for &idx in indices {
        if let Some(arg_type) = registry.get_type(idx)
            && let Some(obj) = &arg_type.cpp_type_object
        {
            keywords.push(',');
            keywords.push_str(prefix);
            keywords.push_str(&obj.name);
        }
    }
    keywords
}
