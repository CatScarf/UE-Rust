use crate::FRigVMValue;
use crate::rig_vm_function::ERigVMPinDirection;
use crate::rig_vm_registry::FRigVMRegistryNoLock;
use crate::rig_vm_struct::FRigVMStructMeta;
use crate::rig_vm_template::{
    ERigVMTemplateTypeCategory, FRigVMTemplateArgument, FRigVMTemplateTypeMap,
};
use crate::rig_vm_type_utils::TRigVMTypeIndex;

/// Conditional value selector dispatch matching UE 6 FRigVMDispatch_If.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchIf;

impl FRigVMDispatchIf {
    pub const CONDITION_NAME: &str = "Condition";
    pub const TRUE_NAME: &str = "True";
    pub const FALSE_NAME: &str = "False";
    pub const RESULT_NAME: &str = "Result";

    /// Resolve operand index to its UE 6 argument name.
    pub fn get_argument_name_for_operand_index(
        operand_index: i32,
        total_operands: i32,
    ) -> &'static str {
        const ARGS: [&str; 4] = [
            FRigVMDispatchIf::CONDITION_NAME,
            FRigVMDispatchIf::TRUE_NAME,
            FRigVMDispatchIf::FALSE_NAME,
            FRigVMDispatchIf::RESULT_NAME,
        ];
        if total_operands != ARGS.len() as i32
            || operand_index < 0
            || operand_index >= total_operands
        {
            return "None";
        }
        ARGS[operand_index as usize]
    }

    /// Build the Condition, True, False, and Result argument descriptors.
    pub fn get_argument_infos(registry: &FRigVMRegistryNoLock) -> Vec<FRigVMTemplateArgument> {
        let cats = vec![
            ERigVMTemplateTypeCategory::SingleAnyValue,
            ERigVMTemplateTypeCategory::ArrayAnyValue,
        ];
        let bool_idx = registry.get_type_index_from_cpp_type("bool");
        vec![
            FRigVMTemplateArgument::from_types(
                Self::CONDITION_NAME,
                ERigVMPinDirection::Input,
                vec![bool_idx],
            ),
            FRigVMTemplateArgument::from_categories(
                Self::TRUE_NAME,
                ERigVMPinDirection::Input,
                cats.clone(),
            ),
            FRigVMTemplateArgument::from_categories(
                Self::FALSE_NAME,
                ERigVMPinDirection::Input,
                cats.clone(),
            ),
            FRigVMTemplateArgument::from_categories(
                Self::RESULT_NAME,
                ERigVMPinDirection::Output,
                cats,
            ),
        ]
    }

    /// Bind True, False, and Result to the resolved branch value type.
    pub fn on_new_argument_type(
        type_index: TRigVMTypeIndex,
        registry: &FRigVMRegistryNoLock,
    ) -> FRigVMTemplateTypeMap {
        let mut map = FRigVMTemplateTypeMap::new();
        map.insert(
            Self::CONDITION_NAME.to_string(),
            registry.get_type_index_from_cpp_type("bool"),
        );
        map.insert(Self::TRUE_NAME.to_string(), type_index);
        map.insert(Self::FALSE_NAME.to_string(), type_index);
        map.insert(Self::RESULT_NAME.to_string(), type_index);
        map
    }

    /// Report ComputeLazily metadata for True and False branch inputs.
    pub fn get_argument_meta_data(argument_name: &str, meta_data_key: &str) -> &'static str {
        if (argument_name == Self::TRUE_NAME || argument_name == Self::FALSE_NAME)
            && meta_data_key == FRigVMStructMeta::COMPUTE_LAZILY
        {
            return "True";
        }
        ""
    }

    /// Evaluate the selected branch eagerly from precomputed values.
    pub fn execute(
        condition: bool,
        true_value: &FRigVMValue,
        false_value: &FRigVMValue,
    ) -> FRigVMValue {
        if condition {
            true_value.clone()
        } else {
            false_value.clone()
        }
    }

    /// Lazily evaluate only the selected branch matching UE 6 ComputeLazyValueIfNecessary.
    pub fn execute_lazy<FT, FF>(condition: bool, compute_true: FT, compute_false: FF) -> FRigVMValue
    where
        FT: FnOnce() -> FRigVMValue,
        FF: FnOnce() -> FRigVMValue,
    {
        if condition {
            compute_true()
        } else {
            compute_false()
        }
    }
}
