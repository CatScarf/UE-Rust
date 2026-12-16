use crate::rig_vm_function::{ERigVMPinDirection, FRigVMExecuteArgument};
use crate::rig_vm_registry::FRigVMRegistryNoLock;
use crate::rig_vm_string_utils::{split_default_value, split_pin_path_at_end};
use crate::rig_vm_struct::FRigVMStructMeta;
use crate::rig_vm_template::{
    ERigVMTemplateTypeCategory, FRigVMTemplateArgument, FRigVMTemplateTypeMap,
};
use crate::rig_vm_type_utils::TRigVMTypeIndex;

/// Reflected enum entry metadata used by FRigVMDispatchSwitchEnum.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMSwitchEnumEntry {
    pub value: i64,
    pub display_name: String,
    pub hidden: bool,
}

/// Shared switch control-flow dispatch helpers matching UE 6 FRigVMDispatch_SwitchBase.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchSwitchBase;

impl FRigVMDispatchSwitchBase {
    pub const INDEX_NAME: &str = "Index";
    pub const CASES_NAME: &str = "Cases";

    /// Resolve operand index to Index or BlockToRun.
    pub fn get_argument_name_for_operand_index(
        operand_index: i32,
        total_operands: i32,
    ) -> &'static str {
        const ARGS: [&str; 2] = [
            FRigVMDispatchSwitchBase::INDEX_NAME,
            FRigVMStructMeta::CONTROL_FLOW_BLOCK_TO_RUN,
        ];
        if total_operands != ARGS.len() as i32
            || operand_index < 0
            || operand_index >= total_operands
        {
            return "None";
        }
        ARGS[operand_index as usize]
    }

    /// Return execute arguments: ExecuteContext (In), Cases (Out), Completed (Out).
    pub fn get_execute_arguments(registry: &FRigVMRegistryNoLock) -> Vec<FRigVMExecuteArgument> {
        let exec_idx = registry.type_index().execute;
        let exec_arr_idx = registry.type_index().execute_array;
        vec![
            FRigVMExecuteArgument::new(
                FRigVMStructMeta::EXECUTE_CONTEXT,
                ERigVMPinDirection::Input,
                exec_idx,
            ),
            FRigVMExecuteArgument::new(Self::CASES_NAME, ERigVMPinDirection::Output, exec_arr_idx),
            FRigVMExecuteArgument::new(
                FRigVMStructMeta::CONTROL_FLOW_COMPLETED,
                ERigVMPinDirection::Output,
                exec_idx,
            ),
        ]
    }

    /// Return FixedSizeArray metadata for Cases.
    pub fn get_argument_meta_data(argument_name: &str, meta_data_key: &str) -> &'static str {
        if argument_name == Self::CASES_NAME && meta_data_key == FRigVMStructMeta::FIXED_SIZE_ARRAY
        {
            return "True";
        }
        ""
    }

    /// Return default serialized value for Cases matching UE 6 "((),())".
    pub fn get_argument_default_value(argument_name: &str) -> &'static str {
        if argument_name == Self::CASES_NAME {
            return "((),())";
        }
        ""
    }

    /// Format the fixed-array block name for a switch case index ("Cases.<N>").
    pub fn get_case_name(index: i32) -> String {
        format!("{}.{index}", Self::CASES_NAME)
    }
}

/// Integer switch control-flow dispatch matching UE 6 FRigVMDispatch_SwitchInt32.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchSwitchInt32;

impl FRigVMDispatchSwitchInt32 {
    /// Build Index and hidden BlockToRun template argument descriptors.
    pub fn get_argument_infos(registry: &FRigVMRegistryNoLock) -> Vec<FRigVMTemplateArgument> {
        let int_idx = registry.get_type_index_from_cpp_type("int32");
        let name_idx = registry.get_type_index_from_cpp_type("FName");
        vec![
            FRigVMTemplateArgument::from_types(
                FRigVMDispatchSwitchBase::INDEX_NAME,
                ERigVMPinDirection::Input,
                vec![int_idx],
            ),
            FRigVMTemplateArgument::from_types(
                FRigVMStructMeta::CONTROL_FLOW_BLOCK_TO_RUN,
                ERigVMPinDirection::Hidden,
                vec![name_idx],
            ),
        ]
    }

    /// Format the display label "Case <N>" for an integer switch case pin.
    pub fn get_case_display_name(index: i32) -> String {
        format!("Case {index}")
    }

    /// Compute the editor display name for a Cases.<N> sub-pin.
    pub fn get_display_name_for_argument(argument_name: &str) -> String {
        let prefix = format!("{}.", FRigVMDispatchSwitchBase::CASES_NAME);
        if argument_name.starts_with(&prefix)
            && let Some((_, right)) = split_pin_path_at_end(argument_name)
            && let Ok(case_index) = right.parse::<i32>()
        {
            return Self::get_case_display_name(case_index);
        }
        argument_name.to_string()
    }

    /// Parse serialized Cases=(...) representation into ordered control-flow block names.
    pub fn get_control_flow_blocks(string_representation: &str) -> Vec<String> {
        let mut blocks = Vec::new();
        if !string_representation.is_empty() {
            let prefix = format!("{}=", FRigVMDispatchSwitchBase::CASES_NAME);
            for pair in split_default_value(string_representation) {
                if let Some(values) = pair.strip_prefix(&prefix) {
                    let cases = split_default_value(values);
                    for case_index in 0..cases.len() {
                        blocks.push(FRigVMDispatchSwitchBase::get_case_name(case_index as i32));
                    }
                    break;
                }
            }
        }
        blocks.push(FRigVMStructMeta::CONTROL_FLOW_COMPLETED.to_string());
        blocks
    }

    /// Advance the switch control-flow state: None -> Cases.<Index> -> Completed.
    pub fn execute(index: i32, block_to_run: &mut String) {
        if block_to_run.is_empty() || block_to_run.eq_ignore_ascii_case("None") {
            *block_to_run = FRigVMDispatchSwitchBase::get_case_name(index);
        } else {
            *block_to_run = FRigVMStructMeta::CONTROL_FLOW_COMPLETED.to_string();
        }
    }
}

/// Enum switch control-flow dispatch matching UE 6 FRigVMDispatch_SwitchEnum.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchSwitchEnum;

impl FRigVMDispatchSwitchEnum {
    /// Build enum Index and hidden BlockToRun template argument descriptors.
    pub fn get_argument_infos(registry: &FRigVMRegistryNoLock) -> Vec<FRigVMTemplateArgument> {
        let name_idx = registry.get_type_index_from_cpp_type("FName");
        vec![
            FRigVMTemplateArgument::from_categories(
                FRigVMDispatchSwitchBase::INDEX_NAME,
                ERigVMPinDirection::Input,
                vec![ERigVMTemplateTypeCategory::SingleEnumValue],
            ),
            FRigVMTemplateArgument::from_types(
                FRigVMStructMeta::CONTROL_FLOW_BLOCK_TO_RUN,
                ERigVMPinDirection::Hidden,
                vec![name_idx],
            ),
        ]
    }

    /// Bind Index to the selected enum type and BlockToRun to FName.
    pub fn on_new_argument_type(
        type_index: TRigVMTypeIndex,
        registry: &FRigVMRegistryNoLock,
    ) -> FRigVMTemplateTypeMap {
        let mut map = FRigVMTemplateTypeMap::new();
        map.insert(FRigVMDispatchSwitchBase::INDEX_NAME.to_string(), type_index);
        map.insert(
            FRigVMStructMeta::CONTROL_FLOW_BLOCK_TO_RUN.to_string(),
            registry.get_type_index_from_cpp_type("FName"),
        );
        map
    }

    /// Build control-flow block names for all non-hidden enum entries (excluding trailing MAX).
    pub fn get_control_flow_blocks(entries: &[FRigVMSwitchEnumEntry]) -> Vec<String> {
        let mut blocks = Vec::new();
        for (idx, entry) in entries.iter().enumerate() {
            if !entry.hidden {
                blocks.push(FRigVMDispatchSwitchBase::get_case_name(idx as i32));
            }
        }
        blocks.push(FRigVMStructMeta::CONTROL_FLOW_COMPLETED.to_string());
        blocks
    }

    /// Resolve the display name for a case index against the enum table.
    pub fn get_case_display_name(index: usize, entries: &[FRigVMSwitchEnumEntry]) -> String {
        entries
            .get(index)
            .map_or_else(|| "None".to_string(), |entry| entry.display_name.clone())
    }

    /// Advance the enum switch state machine by looking up the enum value index.
    pub fn execute(value: i64, entries: &[FRigVMSwitchEnumEntry], block_to_run: &mut String) {
        let found_index = entries.iter().position(|e| e.value == value);
        if (block_to_run.is_empty() || block_to_run.eq_ignore_ascii_case("None"))
            && found_index.is_some()
        {
            if let Some(idx) = found_index {
                *block_to_run = FRigVMDispatchSwitchBase::get_case_name(idx as i32);
            }
        } else {
            *block_to_run = FRigVMStructMeta::CONTROL_FLOW_COMPLETED.to_string();
        }
    }
}
