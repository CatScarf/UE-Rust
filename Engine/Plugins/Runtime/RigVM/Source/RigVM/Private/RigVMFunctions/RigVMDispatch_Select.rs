use crate::FRigVMValue;
use crate::rig_vm_function::ERigVMPinDirection;
use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};
use crate::rig_vm_registry::FRigVMRegistryNoLock;
use crate::rig_vm_string_utils::join_default_value;
use crate::rig_vm_struct::FRigVMStructMeta;
use crate::rig_vm_template::{
    ERigVMTemplateTypeCategory, FRigVMTemplateArgument, FRigVMTemplateTypeMap,
};
use crate::rig_vm_type_utils::TRigVMTypeIndex;

/// Integer-indexed multi-branch selector matching UE 6 FRigVMDispatch_SelectInt32.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchSelectInt32;

impl FRigVMDispatchSelectInt32 {
    pub const INDEX_NAME: &str = "Index";
    pub const VALUES_NAME: &str = "Values";
    pub const RESULT_NAME: &str = "Result";

    /// Resolve operand index to Index, Values.<K>, or Result matching UE 6.
    pub fn get_argument_name_for_operand_index(operand_index: i32, total_operands: i32) -> String {
        if operand_index > 0 && operand_index < total_operands - 1 {
            return format!("{}.{}", Self::VALUES_NAME, operand_index - 1);
        }
        if operand_index == 0 {
            Self::INDEX_NAME.to_string()
        } else {
            Self::RESULT_NAME.to_string()
        }
    }

    /// Build the Index, Values, and Result template argument descriptors.
    pub fn get_argument_infos(registry: &FRigVMRegistryNoLock) -> Vec<FRigVMTemplateArgument> {
        let int_idx = registry.get_type_index_from_cpp_type("int32");
        vec![
            FRigVMTemplateArgument::from_types(
                Self::INDEX_NAME,
                ERigVMPinDirection::Input,
                vec![int_idx],
            ),
            FRigVMTemplateArgument::from_categories(
                Self::VALUES_NAME,
                ERigVMPinDirection::Input,
                vec![
                    ERigVMTemplateTypeCategory::ArrayAnyValue,
                    ERigVMTemplateTypeCategory::ArrayArrayAnyValue,
                ],
            ),
            FRigVMTemplateArgument::from_categories(
                Self::RESULT_NAME,
                ERigVMPinDirection::Output,
                vec![
                    ERigVMTemplateTypeCategory::SingleAnyValue,
                    ERigVMTemplateTypeCategory::ArrayAnyValue,
                ],
            ),
        ]
    }

    /// Resolve array/element pairing between Values and Result.
    pub fn on_new_argument_type(
        argument_name: &str,
        type_index: TRigVMTypeIndex,
        registry: &FRigVMRegistryNoLock,
    ) -> FRigVMTemplateTypeMap {
        let mut map = FRigVMTemplateTypeMap::new();
        map.insert(
            Self::INDEX_NAME.to_string(),
            registry.get_type_index_from_cpp_type("int32"),
        );
        if argument_name == Self::VALUES_NAME {
            map.insert(Self::VALUES_NAME.to_string(), type_index);
            map.insert(
                Self::RESULT_NAME.to_string(),
                registry.get_base_type_from_array_type_index(type_index),
            );
        } else {
            map.insert(
                Self::VALUES_NAME.to_string(),
                registry.get_array_type_from_base_type_index(type_index),
            );
            map.insert(Self::RESULT_NAME.to_string(), type_index);
        }
        map
    }

    /// Return ComputeLazily and FixedSizeArray metadata for Values.
    pub fn get_argument_meta_data(argument_name: &str, meta_data_key: &str) -> &'static str {
        if argument_name == Self::VALUES_NAME
            && (meta_data_key == FRigVMStructMeta::COMPUTE_LAZILY
                || meta_data_key == FRigVMStructMeta::FIXED_SIZE_ARRAY)
        {
            return "True";
        }
        ""
    }

    /// Build the default serialized pin value for Index or a two-entry Values list.
    pub fn get_argument_default_value(argument_name: &str, element_default: &str) -> String {
        if argument_name == Self::INDEX_NAME {
            return "0".to_string();
        }
        if argument_name == Self::VALUES_NAME {
            let elem = if element_default.is_empty() {
                "()"
            } else {
                element_default
            };
            return join_default_value(&[elem.to_string(), elem.to_string()]);
        }
        String::new()
    }

    /// Select value by index, falling back to 0 on out-of-range and logging diagnostics.
    pub fn execute(
        index: i32,
        cases: &[FRigVMValue],
        log: Option<&mut FRigVMLog>,
    ) -> Option<FRigVMValue> {
        if cases.is_empty() {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Error, false),
                    "SelectInt32",
                    0,
                    "SelectInt32: No cases to select from.",
                );
            }
            return None;
        }
        let resolved = if index >= 0 && (index as usize) < cases.len() {
            index as usize
        } else {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "SelectInt32",
                    0,
                    &format!(
                        "SelectInt32: Invalid index {index} - num cases is {}. Falling back to index 0.",
                        cases.len()
                    ),
                );
            }
            0
        };
        cases.get(resolved).cloned()
    }

    /// Lazily evaluate only the selected case index matching UE 6 lazy branch semantics.
    pub fn execute_lazy<F>(
        index: i32,
        num_cases: usize,
        compute_case: F,
        log: Option<&mut FRigVMLog>,
    ) -> Option<FRigVMValue>
    where
        F: FnOnce(usize) -> FRigVMValue,
    {
        if num_cases == 0 {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Error, false),
                    "SelectInt32",
                    0,
                    "SelectInt32: No cases to select from.",
                );
            }
            return None;
        }
        let resolved = if index >= 0 && (index as usize) < num_cases {
            index as usize
        } else {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "SelectInt32",
                    0,
                    &format!(
                        "SelectInt32: Invalid index {index} - num cases is {num_cases}. Falling back to index 0."
                    ),
                );
            }
            0
        };
        Some(compute_case(resolved))
    }
}
