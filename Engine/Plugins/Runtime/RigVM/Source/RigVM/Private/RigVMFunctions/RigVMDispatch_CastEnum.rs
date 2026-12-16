use crate::rig_vm_function::ERigVMPinDirection;
use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};
use crate::rig_vm_registry::FRigVMRegistryNoLock;
use crate::rig_vm_template::{
    ERigVMTemplateTypeCategory, FRigVMTemplateArgument, FRigVMTemplateTypeMap,
};
use crate::rig_vm_type_utils::{ERigVMTypeObjectKind, TRigVMTypeIndex};

/// Return true only for a single non-array enum type registered in the RigVM registry.
pub fn is_single_enum_seed(type_index: TRigVMTypeIndex, registry: &FRigVMRegistryNoLock) -> bool {
    if registry.is_array_type(type_index) {
        return false;
    }
    registry
        .get_type(type_index)
        .and_then(|t| t.cpp_type_object.as_ref())
        .is_some_and(|obj| obj.kind == ERigVMTypeObjectKind::Enum)
}

/// Enum-to-int32 cast dispatch matching UE 6 FRigVMDispatch_CastEnumToInt.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchCastEnumToInt;

impl FRigVMDispatchCastEnumToInt {
    pub const VALUE_NAME: &str = "Value";
    pub const RESULT_NAME: &str = "Result";

    /// Build Value (SingleEnumValue) and Result (int32) argument descriptors.
    pub fn get_argument_infos(registry: &FRigVMRegistryNoLock) -> Vec<FRigVMTemplateArgument> {
        let int_idx = registry.get_type_index_from_cpp_type("int32");
        vec![
            FRigVMTemplateArgument::from_categories(
                Self::VALUE_NAME,
                ERigVMPinDirection::Input,
                vec![ERigVMTemplateTypeCategory::SingleEnumValue],
            ),
            FRigVMTemplateArgument::from_types(
                Self::RESULT_NAME,
                ERigVMPinDirection::Output,
                vec![int_idx],
            ),
        ]
    }

    /// Generate type permutations when seeded with a single enum Value argument.
    pub fn get_permutations_from_argument_type(
        argument_name: &str,
        type_index: TRigVMTypeIndex,
        registry: &FRigVMRegistryNoLock,
    ) -> Vec<FRigVMTemplateTypeMap> {
        if argument_name == Self::VALUE_NAME && is_single_enum_seed(type_index, registry) {
            let mut map = FRigVMTemplateTypeMap::new();
            map.insert(Self::VALUE_NAME.to_string(), type_index);
            map.insert(
                Self::RESULT_NAME.to_string(),
                registry.get_type_index_from_cpp_type("int32"),
            );
            return vec![map];
        }
        Vec::new()
    }

    /// Return the editor display title "Cast to int".
    pub fn get_node_title() -> &'static str {
        "Cast to int"
    }

    /// Cast a signed enum underlying value to i32, reporting an error on INDEX_NONE (-1).
    pub fn execute(value: i64, log: Option<&mut FRigVMLog>) -> i32 {
        let result = value as i32;
        if result == -1
            && let Some(vm_log) = log
        {
            vm_log.report(
                FRigVMLogSettings::new(ERigVMLogSeverity::Error, false),
                "CastEnumToInt",
                0,
                "Enum value invalid",
            );
        }
        result
    }
}

/// Int32-to-enum cast dispatch matching UE 6 FRigVMDispatch_CastIntToEnum.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchCastIntToEnum;

impl FRigVMDispatchCastIntToEnum {
    pub const VALUE_NAME: &str = "Value";
    pub const RESULT_NAME: &str = "Result";

    /// Build Value (int32) and Result (SingleEnumValue) argument descriptors.
    pub fn get_argument_infos(registry: &FRigVMRegistryNoLock) -> Vec<FRigVMTemplateArgument> {
        let int_idx = registry.get_type_index_from_cpp_type("int32");
        vec![
            FRigVMTemplateArgument::from_types(
                Self::VALUE_NAME,
                ERigVMPinDirection::Input,
                vec![int_idx],
            ),
            FRigVMTemplateArgument::from_categories(
                Self::RESULT_NAME,
                ERigVMPinDirection::Output,
                vec![ERigVMTemplateTypeCategory::SingleEnumValue],
            ),
        ]
    }

    /// Generate type permutations when seeded with a single enum Result argument.
    pub fn get_permutations_from_argument_type(
        argument_name: &str,
        type_index: TRigVMTypeIndex,
        registry: &FRigVMRegistryNoLock,
    ) -> Vec<FRigVMTemplateTypeMap> {
        if argument_name == Self::RESULT_NAME && is_single_enum_seed(type_index, registry) {
            let mut map = FRigVMTemplateTypeMap::new();
            map.insert(
                Self::VALUE_NAME.to_string(),
                registry.get_type_index_from_cpp_type("int32"),
            );
            map.insert(Self::RESULT_NAME.to_string(), type_index);
            return vec![map];
        }
        Vec::new()
    }

    /// Return the editor display title "Cast to enum".
    pub fn get_node_title() -> &'static str {
        "Cast to enum"
    }

    /// Cast an i32 into an enum's underlying integer representation, logging INDEX_NONE.
    pub fn execute(value: i32, log: Option<&mut FRigVMLog>) -> i64 {
        if value == -1
            && let Some(vm_log) = log
        {
            vm_log.report(
                FRigVMLogSettings::new(ERigVMLogSeverity::Error, false),
                "CastIntToEnum",
                0,
                "Enum value invalid",
            );
        }
        i64::from(value)
    }
}
