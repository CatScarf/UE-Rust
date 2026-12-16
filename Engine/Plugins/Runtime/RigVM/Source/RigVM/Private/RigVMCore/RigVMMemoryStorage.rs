use crate::rig_vm_memory_common::FRigVMInstructionSetExecuteState;
use crate::rig_vm_property_bag::FRigVMPropertyBag;
use crate::rig_vm_property_path::FRigVMPropertyPath;
use crate::rig_vm_string_utils::join_two;
use crate::rig_vm_variant::{hash_combine_u32, hash_str_u32};
use crate::{ERigVMMemoryType, FRigVMValue};

/// Execution status returned by lazy branches matching UE 6 ERigVMExecuteResult.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ERigVMExecuteResult {
    Failed,
    Succeeded,
    Halted,
}

/// Full branch metadata record matching UE 6 FRigVMBranchInfo in RigVMMemoryStorage.h.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMStorageBranchInfo {
    pub index: i32,
    pub label: String,
    pub instruction_index: i32,
    pub argument_index: i32,
    pub first_instruction: i32,
    pub last_instruction: i32,
}

impl Default for FRigVMStorageBranchInfo {
    /// Construct an invalid branch info descriptor with -1 sentinels.
    fn default() -> Self {
        Self {
            index: -1,
            label: String::new(),
            instruction_index: -1,
            argument_index: -1,
            first_instruction: -1,
            last_instruction: -1,
        }
    }
}

impl FRigVMStorageBranchInfo {
    /// Return true when this branch is bound to a valid instruction index.
    pub const fn is_valid(&self) -> bool {
        self.instruction_index >= 0
    }

    /// Compute the UE 6 branch info hash across label and instruction bounds.
    pub fn type_hash(&self) -> u32 {
        let mut h = hash_str_u32(&self.label);
        h = hash_combine_u32(h, self.instruction_index as u32);
        h = hash_combine_u32(h, self.argument_index as u32);
        h = hash_combine_u32(h, self.first_instruction as u32);
        hash_combine_u32(h, self.last_instruction as u32)
    }

    /// Build the UE 6 fixed-array element branch label matching GetFixedArrayLabel.
    pub fn get_fixed_array_label(array_name: &str, element_name: &str) -> String {
        join_two(array_name, &element_name.replace('_', ""), "_", None, None)
    }
}

/// Forwarded argument indirection record matching UE 6 FRigVMForwardedMemoryHandle.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMForwardedMemoryHandle {
    pub property_index: Option<usize>,
    pub memory_bank: Option<ERigVMMemoryType>,
}

impl FRigVMForwardedMemoryHandle {
    /// Clear the forwarded handle binding.
    pub fn reset(&mut self) {
        self.property_index = None;
        self.memory_bank = None;
    }
}

/// Lazy branch evaluator matching UE 6 FRigVMLazyBranch.
#[derive(Debug, Clone)]
pub struct FRigVMLazyBranch {
    pub branch_info: FRigVMStorageBranchInfo,
    pub execution_count: u64,
}

impl FRigVMLazyBranch {
    /// Construct a lazy branch descriptor for the given branch index.
    pub fn new(branch_index: i32, label: impl Into<String>) -> Self {
        Self {
            branch_info: FRigVMStorageBranchInfo {
                index: branch_index,
                label: label.into(),
                ..FRigVMStorageBranchInfo::default()
            },
            execution_count: 0,
        }
    }

    /// Execute the branch callback only if the slice/callstack cache reports it stale.
    pub fn execute_if_required(
        &mut self,
        cache: &mut FRigVMInstructionSetExecuteState,
        slice_hash: u32,
        callstack_hash: u32,
        mut callback: impl FnMut() -> ERigVMExecuteResult,
    ) -> ERigVMExecuteResult {
        let lazy_hash = hash_combine_u32(callstack_hash, self.branch_info.index as u32);
        if cache.requires_execute(slice_hash, lazy_hash) {
            self.execution_count += 1;
            callback()
        } else {
            ERigVMExecuteResult::Succeeded
        }
    }
}

/// Indexed handle into a URigVMMemoryStorage container with optional property path and slice.
#[derive(Debug, Clone)]
pub struct FRigVMStorageMemoryHandle {
    pub property_index: usize,
    pub property_path: Option<FRigVMPropertyPath>,
    pub is_forwarded: bool,
}

impl FRigVMStorageMemoryHandle {
    /// Construct a memory handle referencing a property slot and optional path.
    pub fn new(property_index: usize, property_path: Option<FRigVMPropertyPath>) -> Self {
        Self {
            property_index,
            property_path,
            is_forwarded: false,
        }
    }

    /// Read input data from memory storage, traversing slice and property path when present.
    pub fn get_input_data<'a>(
        &self,
        storage: &'a URigVMMemoryStorage,
        slice_index: Option<usize>,
    ) -> Option<&'a FRigVMValue> {
        let mut value = storage.get_value(self.property_index)?;
        if let Some(slice_idx) = slice_index
            && let FRigVMValue::Array(slices) = value
        {
            value = slices.get(slice_idx)?;
        }
        if let Some(ref path) = self.property_path {
            path.resolve_value(value)
        } else {
            Some(value)
        }
    }

    /// Access mutable output data in memory storage, traversing slice and property path.
    pub fn get_output_data<'a>(
        &self,
        storage: &'a mut URigVMMemoryStorage,
        slice_index: Option<usize>,
    ) -> Option<&'a mut FRigVMValue> {
        let mut value = storage.get_value_mut(self.property_index)?;
        if let Some(slice_idx) = slice_index
            && let FRigVMValue::Array(slices) = value
        {
            value = slices.get_mut(slice_idx)?;
        }
        if let Some(ref path) = self.property_path {
            path.resolve_value_mut(value)
        } else {
            Some(value)
        }
    }
}

/// Dynamic memory storage object matching UE 6 URigVMMemoryStorage.
#[derive(Debug, Clone)]
pub struct URigVMMemoryStorage {
    pub memory_type: ERigVMMemoryType,
    pub property_bag: FRigVMPropertyBag,
    pub property_paths: Vec<FRigVMPropertyPath>,
}

impl Default for URigVMMemoryStorage {
    /// Construct an empty Work memory storage container.
    fn default() -> Self {
        Self::new(ERigVMMemoryType::Work)
    }
}

impl URigVMMemoryStorage {
    /// Construct an empty memory storage container of the specified bank type.
    pub fn new(memory_type: ERigVMMemoryType) -> Self {
        Self {
            memory_type,
            property_bag: FRigVMPropertyBag::new(),
            property_paths: Vec::new(),
        }
    }

    /// Return the number of stored properties.
    pub fn num(&self) -> usize {
        self.property_bag.num()
    }

    /// Look up a property value immutably by index.
    pub fn get_value(&self, index: usize) -> Option<&FRigVMValue> {
        self.property_bag.get_value(index)
    }

    /// Look up a property value mutably by index.
    pub fn get_value_mut(&mut self, index: usize) -> Option<&mut FRigVMValue> {
        self.property_bag.get_value_mut(index)
    }

    /// Look up a property index by name.
    pub fn get_property_index_by_name(&self, name: &str) -> Option<usize> {
        self.property_bag.get_property_index_by_name(name)
    }

    /// Export a property value as text by index.
    pub fn get_data_as_string(&self, index: usize) -> String {
        self.property_bag.get_data_as_string(index)
    }

    /// Import a property value from text by index.
    pub fn set_data_from_string(&mut self, index: usize, text: &str) -> bool {
        self.property_bag.set_data_from_string(index, text)
    }

    /// Copy all matching properties from another memory storage into this storage.
    pub fn copy_from(&mut self, source: &Self) -> usize {
        let mut copied = 0usize;
        let names: Vec<String> = self
            .property_bag
            .descriptions()
            .iter()
            .map(|d| d.name.clone())
            .collect();
        for (idx, name) in names.iter().enumerate() {
            if let Some(src_idx) = source.get_property_index_by_name(name)
                && let Some(src_val) = source.get_value(src_idx).cloned()
                && let Some(dst_val) = self.property_bag.get_value_mut(idx)
            {
                *dst_val = src_val;
                copied += 1;
            }
        }
        copied
    }
}
