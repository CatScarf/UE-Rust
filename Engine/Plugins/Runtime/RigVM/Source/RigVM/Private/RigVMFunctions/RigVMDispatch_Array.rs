use crate::FRigVMValue;
use crate::rig_vm_dispatch_core::values_identical;
use crate::rig_vm_function::{ERigVMPinDirection, FRigVMExecuteArgument};
use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};
use crate::rig_vm_registry::FRigVMRegistryNoLock;
use crate::rig_vm_string_utils::join_default_value;
use crate::rig_vm_struct::FRigVMStructMeta;
use crate::rig_vm_template::{
    ERigVMTemplateTypeCategory, FRigVMTemplateArgument, FRigVMTemplateTypeMap,
};
use crate::rig_vm_type_utils::TRigVMTypeIndex;
use crate::rig_vm_variant::{hash_combine_u32, hash_str_u32};
use std::collections::HashMap;

/// Default maximum RigVM dynamic array length matching UE 6 FRigVMExecuteContext limit.
pub const DEFAULT_RIG_VM_MAX_ARRAY_SIZE: usize = 100_000;

/// Bytecode array opcode subset mapped by FRigVMDispatch_ArrayBase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigVMArrayOpKind {
    ArrayReset,
    ArrayGetNum,
    ArraySetNum,
    ArrayGetAtIndex,
    ArraySetAtIndex,
    ArrayAdd,
    ArrayInsert,
    ArrayRemove,
    ArrayFind,
    ArrayAppend,
    ArrayClone,
    ArrayIterator,
    ArrayUnion,
    ArrayDifference,
    ArrayIntersection,
    ArrayReverse,
}

/// Shared array dispatch metadata and hashing utilities matching UE 6 FRigVMDispatch_ArrayBase.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayBase;

impl FRigVMDispatchArrayBase {
    pub const ARRAY_NAME: &str = "Array";
    pub const VALUES_NAME: &str = "Values";
    pub const NUM_NAME: &str = "Num";
    pub const IS_EMPTY_NAME: &str = "IsEmpty";
    pub const INDEX_NAME: &str = "Index";
    pub const ELEMENT_NAME: &str = "Element";
    pub const SUCCESS_NAME: &str = "Success";
    pub const OTHER_NAME: &str = "Other";
    pub const CLONE_NAME: &str = "Clone";
    pub const COUNT_NAME: &str = "Count";
    pub const RATIO_NAME: &str = "Ratio";
    pub const RESULT_NAME: &str = "Result";

    /// Return the UE 6 dispatch factory struct name for a given array opcode.
    pub fn get_factory_struct_name(op: ERigVMArrayOpKind) -> &'static str {
        match op {
            ERigVMArrayOpKind::ArrayReset => "RigVMDispatch_ArrayReset",
            ERigVMArrayOpKind::ArrayGetNum => "RigVMDispatch_ArrayGetNum",
            ERigVMArrayOpKind::ArraySetNum => "RigVMDispatch_ArraySetNum",
            ERigVMArrayOpKind::ArrayGetAtIndex => "RigVMDispatch_ArrayGetAtIndex",
            ERigVMArrayOpKind::ArraySetAtIndex => "RigVMDispatch_ArraySetAtIndex",
            ERigVMArrayOpKind::ArrayAdd => "RigVMDispatch_ArrayAdd",
            ERigVMArrayOpKind::ArrayInsert => "RigVMDispatch_ArrayInsert",
            ERigVMArrayOpKind::ArrayRemove => "RigVMDispatch_ArrayRemove",
            ERigVMArrayOpKind::ArrayFind => "RigVMDispatch_ArrayFind",
            ERigVMArrayOpKind::ArrayAppend => "RigVMDispatch_ArrayAppend",
            ERigVMArrayOpKind::ArrayClone => "RigVMDispatch_ArrayClone",
            ERigVMArrayOpKind::ArrayIterator => "RigVMDispatch_ArrayIterator",
            ERigVMArrayOpKind::ArrayUnion => "RigVMDispatch_ArrayUnion",
            ERigVMArrayOpKind::ArrayDifference => "RigVMDispatch_ArrayDifference",
            ERigVMArrayOpKind::ArrayIntersection => "RigVMDispatch_ArrayIntersection",
            ERigVMArrayOpKind::ArrayReverse => "RigVMDispatch_ArrayReverse",
        }
    }

    /// Return the prefixed factory name "DISPATCH_<StructName>" matching UE 6.
    pub fn get_factory_name_for_op_code(op: ERigVMArrayOpKind) -> String {
        format!("DISPATCH_{}", Self::get_factory_struct_name(op))
    }

    /// Create a typed template argument matching UE 6 FRigVMDispatch_ArrayBase::CreateArgumentInfo.
    pub fn create_argument_info(
        name: &str,
        direction: ERigVMPinDirection,
        registry: &FRigVMRegistryNoLock,
    ) -> Option<FRigVMTemplateArgument> {
        if matches!(
            name,
            Self::ARRAY_NAME
                | Self::VALUES_NAME
                | Self::OTHER_NAME
                | Self::CLONE_NAME
                | Self::RESULT_NAME
        ) {
            return Some(FRigVMTemplateArgument::from_categories(
                name,
                direction,
                vec![ERigVMTemplateTypeCategory::ArrayAnyValue],
            ));
        }
        if name == Self::ELEMENT_NAME {
            return Some(FRigVMTemplateArgument::from_categories(
                name,
                direction,
                vec![ERigVMTemplateTypeCategory::SingleAnyValue],
            ));
        }
        if matches!(name, Self::NUM_NAME | Self::INDEX_NAME | Self::COUNT_NAME) {
            return Some(FRigVMTemplateArgument::from_types(
                name,
                direction,
                vec![registry.get_type_index_from_cpp_type("int32")],
            ));
        }
        if matches!(name, Self::SUCCESS_NAME | Self::IS_EMPTY_NAME) {
            return Some(FRigVMTemplateArgument::from_types(
                name,
                direction,
                vec![registry.get_type_index_from_cpp_type("bool")],
            ));
        }
        if name == Self::RATIO_NAME {
            return Some(FRigVMTemplateArgument::from_types(
                name,
                direction,
                vec![registry.get_type_index_from_cpp_type("float")],
            ));
        }
        None
    }

    /// Return default execute arguments for mutable array operations.
    pub fn mutable_execute_arguments(
        registry: &FRigVMRegistryNoLock,
    ) -> Vec<FRigVMExecuteArgument> {
        vec![FRigVMExecuteArgument::new(
            FRigVMStructMeta::EXECUTE_CONTEXT,
            ERigVMPinDirection::IO,
            registry.type_index().execute,
        )]
    }

    /// Compute a stable 32-bit value hash for set-based array operations.
    pub fn hash_value(value: &FRigVMValue) -> u32 {
        match value {
            FRigVMValue::Bool(v) => u32::from(*v),
            FRigVMValue::Int(v) => *v as u32,
            FRigVMValue::UInt(v) => *v,
            FRigVMValue::Float(v) => v.to_bits(),
            FRigVMValue::Double(v) => {
                let bits = v.to_bits();
                hash_combine_u32(bits as u32, (bits >> 32) as u32)
            }
            FRigVMValue::Name(s) => hash_str_u32(s),
            FRigVMValue::Array(items) => items.iter().fold(0x9e37_79b9u32, |acc, item| {
                hash_combine_u32(acc, Self::hash_value(item))
            }),
            FRigVMValue::Struct(fields) => fields.iter().fold(0x85eb_ca6bu32, |acc, (k, v)| {
                hash_combine_u32(acc, hash_combine_u32(hash_str_u32(k), Self::hash_value(v)))
            }),
        }
    }

    /// Build a first-occurrence index map keyed by value hash preserving insertion order.
    pub fn get_array_hash(array: &[FRigVMValue]) -> (Vec<(u32, usize)>, HashMap<u32, usize>) {
        let mut ordered = Vec::with_capacity(array.len());
        let mut map = HashMap::with_capacity(array.len());
        for (idx, item) in array.iter().enumerate() {
            let h = Self::hash_value(item);
            if let std::collections::hash_map::Entry::Vacant(slot) = map.entry(h) {
                slot.insert(idx);
                ordered.push((h, idx));
            }
        }
        (ordered, map)
    }

    /// Validate an array size against the configured maximum limit.
    pub fn is_valid_array_size(size: i32, max_size: usize) -> bool {
        size >= 0 && (size as usize) <= max_size
    }

    /// Resolve a signed array index with Python-style negative wrapping matching RigVM ExecuteContext.
    pub fn resolve_array_index(index: i32, len: usize) -> Option<usize> {
        if len == 0 {
            return None;
        }
        let adjusted = if index < 0 {
            len as i64 + i64::from(index)
        } else {
            i64::from(index)
        };
        if adjusted >= 0 && (adjusted as usize) < len {
            Some(adjusted as usize)
        } else {
            None
        }
    }
}

/// Array construction dispatch matching UE 6 FRigVMDispatch_ArrayMake.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayMake;

impl FRigVMDispatchArrayMake {
    /// Return default single-element serialized array value.
    pub fn get_default_values(element_default: &str) -> String {
        let elem = if element_default.is_empty() {
            "()"
        } else {
            element_default
        };
        join_default_value(&[elem.to_string()])
    }

    /// Create an array from the input element slice if within max_size.
    pub fn execute(values: &[FRigVMValue], max_size: usize) -> Vec<FRigVMValue> {
        if values.len() <= max_size {
            values.to_vec()
        } else {
            Vec::new()
        }
    }
}

/// Array clear dispatch matching UE 6 FRigVMDispatch_ArrayReset.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayReset;

impl FRigVMDispatchArrayReset {
    /// Clear all elements from the target array.
    pub fn execute(array: &mut Vec<FRigVMValue>) {
        array.clear();
    }
}

/// Array length query dispatch matching UE 6 FRigVMDispatch_ArrayGetNum.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayGetNum;

impl FRigVMDispatchArrayGetNum {
    /// Return the current element count of an array.
    pub fn execute(array: &[FRigVMValue]) -> i32 {
        array.len() as i32
    }
}

/// Array resize dispatch matching UE 6 FRigVMDispatch_ArraySetNum.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArraySetNum;

impl FRigVMDispatchArraySetNum {
    /// Resize the target array using default_element when growing.
    pub fn execute(
        array: &mut Vec<FRigVMValue>,
        num: i32,
        default_element: &FRigVMValue,
        max_size: usize,
    ) {
        if FRigVMDispatchArrayBase::is_valid_array_size(num, max_size) {
            array.resize(num as usize, default_element.clone());
        }
    }
}

/// Array emptiness check dispatch matching UE 6 FRigVMDispatch_ArrayIsEmpty.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayIsEmpty;

impl FRigVMDispatchArrayIsEmpty {
    /// Return true when the array contains zero elements.
    pub fn execute(array: &[FRigVMValue]) -> bool {
        array.is_empty()
    }
}

/// Array fill-initialize dispatch matching UE 6 FRigVMDispatch_ArrayInit.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayInit;

impl FRigVMDispatchArrayInit {
    /// Clear and initialize the array with num copies of element.
    pub fn execute(array: &mut Vec<FRigVMValue>, num: i32, element: &FRigVMValue, max_size: usize) {
        if FRigVMDispatchArrayBase::is_valid_array_size(num, max_size) {
            array.clear();
            array.resize(num as usize, element.clone());
        }
    }
}

/// Array element read dispatch matching UE 6 FRigVMDispatch_ArrayGetAtIndex.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayGetAtIndex;

impl FRigVMDispatchArrayGetAtIndex {
    /// Read the element at index (supporting negative wrapping) into output when valid.
    pub fn execute(array: &[FRigVMValue], index: i32) -> Option<FRigVMValue> {
        FRigVMDispatchArrayBase::resolve_array_index(index, array.len())
            .and_then(|idx| array.get(idx).cloned())
    }
}

/// Array element write dispatch matching UE 6 FRigVMDispatch_ArraySetAtIndex.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArraySetAtIndex;

impl FRigVMDispatchArraySetAtIndex {
    /// Overwrite the element at index (supporting negative wrapping) when valid.
    pub fn execute(array: &mut [FRigVMValue], index: i32, element: FRigVMValue) -> bool {
        if let Some(idx) = FRigVMDispatchArrayBase::resolve_array_index(index, array.len()) {
            array[idx] = element;
            return true;
        }
        false
    }
}

/// Array push-back dispatch matching UE 6 FRigVMDispatch_ArrayAdd.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayAdd;

impl FRigVMDispatchArrayAdd {
    /// Append element if within max_size and return its index or -1.
    pub fn execute(array: &mut Vec<FRigVMValue>, element: FRigVMValue, max_size: usize) -> i32 {
        if array.len() < max_size {
            let idx = array.len() as i32;
            array.push(element);
            idx
        } else {
            -1
        }
    }
}

/// Array insertion dispatch matching UE 6 FRigVMDispatch_ArrayInsert.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayInsert;

impl FRigVMDispatchArrayInsert {
    /// Insert element at a wrapped and clamped index matching UE 6 ArrayInsert.
    pub fn execute(
        array: &mut Vec<FRigVMValue>,
        index: i32,
        element: FRigVMValue,
        max_size: usize,
    ) {
        if array.len() < max_size {
            let mut resolved = index;
            if resolved < 0 {
                resolved += array.len() as i32;
            }
            let clamped = resolved.clamp(0, array.len() as i32) as usize;
            array.insert(clamped, element);
        }
    }
}

/// Array removal dispatch matching UE 6 FRigVMDispatch_ArrayRemove.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayRemove;

impl FRigVMDispatchArrayRemove {
    /// Remove the element at index (supporting negative wrapping) when valid.
    pub fn execute(array: &mut Vec<FRigVMValue>, index: i32) -> bool {
        if let Some(idx) = FRigVMDispatchArrayBase::resolve_array_index(index, array.len()) {
            array.remove(idx);
            return true;
        }
        false
    }
}

/// Array in-place reversal dispatch matching UE 6 FRigVMDispatch_ArrayReverse.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayReverse;

impl FRigVMDispatchArrayReverse {
    /// Reverse array element ordering in place.
    pub fn execute(array: &mut [FRigVMValue]) {
        array.reverse();
    }
}

/// Array linear search dispatch matching UE 6 FRigVMDispatch_ArrayFind.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayFind;

impl FRigVMDispatchArrayFind {
    /// Find the first element equal to target and return (index_or_neg1, found).
    pub fn execute(array: &[FRigVMValue], element: &FRigVMValue) -> (i32, bool) {
        for (idx, item) in array.iter().enumerate() {
            if values_identical(item, element) {
                return (idx as i32, true);
            }
        }
        (-1, false)
    }
}

/// Array concatenation dispatch matching UE 6 FRigVMDispatch_ArrayAppend.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayAppend;

impl FRigVMDispatchArrayAppend {
    /// Append all elements from other to array when the resulting size fits max_size.
    pub fn execute(array: &mut Vec<FRigVMValue>, other: &[FRigVMValue], max_size: usize) {
        if !other.is_empty() && array.len() + other.len() <= max_size {
            array.extend_from_slice(other);
        }
    }
}

/// Array duplicate dispatch matching UE 6 FRigVMDispatch_ArrayClone.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayClone;

impl FRigVMDispatchArrayClone {
    /// Return a deep clone of the input array.
    pub fn execute(array: &[FRigVMValue]) -> Vec<FRigVMValue> {
        array.to_vec()
    }
}

/// Unique array union dispatch matching UE 6 FRigVMDispatch_ArrayUnion.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayUnion;

impl FRigVMDispatchArrayUnion {
    /// Merge unique elements of other into array while deduplicating array itself.
    pub fn execute(array: &mut Vec<FRigVMValue>, other: &[FRigVMValue], max_size: usize) {
        if other.is_empty() {
            return;
        }
        let (ordered_a, hash_a) = FRigVMDispatchArrayBase::get_array_hash(array);
        let (ordered_b, _) = FRigVMDispatchArrayBase::get_array_hash(other);
        let mut final_count = ordered_a.len();
        let mut other_indices = Vec::with_capacity(ordered_b.len());
        for (hash_val, idx) in ordered_b {
            if !hash_a.contains_key(&hash_val) {
                final_count += 1;
                if final_count > max_size {
                    break;
                }
                other_indices.push(idx);
            }
        }
        if final_count <= max_size {
            let snapshot = array.clone();
            array.clear();
            for (_, idx) in ordered_a {
                array.push(snapshot[idx].clone());
            }
            for idx in other_indices {
                array.push(other[idx].clone());
            }
        }
    }
}

/// Symmetric set-difference dispatch matching UE 6 FRigVMDispatch_ArrayDifference.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayDifference;

impl FRigVMDispatchArrayDifference {
    /// Return elements present in exactly one of array or other.
    pub fn execute(array: &[FRigVMValue], other: &[FRigVMValue]) -> Vec<FRigVMValue> {
        let (ordered_a, hash_a) = FRigVMDispatchArrayBase::get_array_hash(array);
        let (ordered_b, hash_b) = FRigVMDispatchArrayBase::get_array_hash(other);
        let mut result = Vec::new();
        for (h, idx) in ordered_a {
            if !hash_b.contains_key(&h) {
                result.push(array[idx].clone());
            }
        }
        for (h, idx) in ordered_b {
            if !hash_a.contains_key(&h) {
                result.push(other[idx].clone());
            }
        }
        result
    }
}

/// Set-intersection dispatch matching UE 6 FRigVMDispatch_ArrayIntersection.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayIntersection;

impl FRigVMDispatchArrayIntersection {
    /// Return unique elements present in both array and other.
    pub fn execute(array: &[FRigVMValue], other: &[FRigVMValue]) -> Vec<FRigVMValue> {
        let (ordered_a, _) = FRigVMDispatchArrayBase::get_array_hash(array);
        let (_, hash_b) = FRigVMDispatchArrayBase::get_array_hash(other);
        let mut result = Vec::new();
        for (h, idx) in ordered_a {
            if hash_b.contains_key(&h) {
                result.push(array[idx].clone());
            }
        }
        result
    }
}

/// Per-loop state for FRigVMDispatch_ArrayIterator execution.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigVMArrayIteratorState {
    pub element: Option<FRigVMValue>,
    pub index: i32,
    pub count: i32,
    pub ratio: f32,
    pub block_to_run: String,
}

/// For-each array loop dispatch matching UE 6 FRigVMDispatch_ArrayIterator.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMDispatchArrayIterator;

impl FRigVMDispatchArrayIterator {
    /// Return control-flow block names: ExecuteContext and Completed.
    pub fn get_control_flow_blocks() -> [&'static str; 2] {
        [
            FRigVMStructMeta::EXECUTE_CONTEXT,
            FRigVMStructMeta::CONTROL_FLOW_COMPLETED,
        ]
    }

    /// Return true when block_name is sliced per iteration (ExecuteContext).
    pub fn is_control_flow_block_sliced(block_name: &str) -> bool {
        block_name == FRigVMStructMeta::EXECUTE_CONTEXT
    }

    /// Resolve array/element template types for the iterator node.
    pub fn on_new_argument_type(
        argument_name: &str,
        type_index: TRigVMTypeIndex,
        registry: &FRigVMRegistryNoLock,
    ) -> FRigVMTemplateTypeMap {
        let mut map = FRigVMTemplateTypeMap::new();
        let (array_idx, elem_idx) = if argument_name == FRigVMDispatchArrayBase::ARRAY_NAME {
            if !registry.is_array_type(type_index) {
                return map;
            }
            (
                type_index,
                registry.get_base_type_from_array_type_index(type_index),
            )
        } else if argument_name == FRigVMDispatchArrayBase::ELEMENT_NAME {
            (
                registry.get_array_type_from_base_type_index(type_index),
                type_index,
            )
        } else {
            return map;
        };
        map.insert(FRigVMDispatchArrayBase::ARRAY_NAME.to_string(), array_idx);
        map.insert(FRigVMDispatchArrayBase::ELEMENT_NAME.to_string(), elem_idx);
        map.insert(
            FRigVMDispatchArrayBase::INDEX_NAME.to_string(),
            registry.get_type_index_from_cpp_type("int32"),
        );
        map.insert(
            FRigVMDispatchArrayBase::COUNT_NAME.to_string(),
            registry.get_type_index_from_cpp_type("int32"),
        );
        map.insert(
            FRigVMDispatchArrayBase::RATIO_NAME.to_string(),
            registry.get_type_index_from_cpp_type("float"),
        );
        map.insert(
            FRigVMStructMeta::CONTROL_FLOW_BLOCK_TO_RUN.to_string(),
            registry.get_type_index_from_cpp_type("FName"),
        );
        map
    }

    /// Step the for-each loop one iteration matching UE 6 ArrayIterator::Execute.
    pub fn execute(
        array: &[FRigVMValue],
        state: &mut FRigVMArrayIteratorState,
        log: Option<&mut FRigVMLog>,
    ) {
        if state.block_to_run.is_empty() || state.block_to_run.eq_ignore_ascii_case("None") {
            state.block_to_run = FRigVMStructMeta::EXECUTE_CONTEXT.to_string();
            state.count = array.len() as i32;
            state.index = -1;
            state.ratio = 0.0;
        }
        let num = array.len() as i32;
        if num != state.count
            && let Some(vm_log) = log
        {
            vm_log.report(
                FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                "ArrayIterator",
                0,
                &format!(
                    "ArrayIterator: The size of the array has changed inside the loop (initially {}, current {num}).",
                    state.count
                ),
            );
        }
        state.index += 1;
        state.ratio = if num > 1 {
            state.index as f32 / (num - 1) as f32
        } else {
            0.0
        };
        if state.index >= num {
            state.block_to_run = FRigVMStructMeta::CONTROL_FLOW_COMPLETED.to_string();
            return;
        }
        if state.index >= 0 {
            state.element = array.get(state.index as usize).cloned();
        }
    }
}
