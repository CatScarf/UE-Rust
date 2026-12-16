use crate::ERigVMMemoryType;
use crate::rig_vm_variant::hash_combine_u32;
use std::collections::HashMap;

/// Runtime lazy-branch execution cache matching UE 6 FRigVMInstructionSetExecuteState.
#[derive(Debug, Default, Clone)]
pub struct FRigVMInstructionSetExecuteState {
    pub slice_hash_to_call_stack_hash: HashMap<u32, u32>,
}

impl FRigVMInstructionSetExecuteState {
    /// Create an empty instruction-set execution cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return true and update the cache when a lazy branch has not run for this slice/callstack.
    pub fn requires_execute(&mut self, slice_hash: u32, hash_for_lazy_branch: u32) -> bool {
        let entry = self
            .slice_hash_to_call_stack_hash
            .entry(slice_hash)
            .or_insert(u32::MAX);
        if *entry != hash_for_lazy_branch {
            *entry = hash_for_lazy_branch;
            true
        } else {
            false
        }
    }

    /// Clear all cached lazy-branch hashes.
    pub fn reset(&mut self) {
        self.slice_hash_to_call_stack_hash.clear();
    }
}

/// Compact register operand address matching UE 6 FRigVMOperand (with u16 sentinels).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FRigVMCommonOperand {
    memory_type: ERigVMMemoryType,
    register_index: u16,
    register_offset: u16,
}

impl Default for FRigVMCommonOperand {
    /// Construct an invalid Work-memory operand with sentinel register/offset indices.
    fn default() -> Self {
        Self {
            memory_type: ERigVMMemoryType::Work,
            register_index: u16::MAX,
            register_offset: u16::MAX,
        }
    }
}

impl FRigVMCommonOperand {
    /// Construct an operand from memory bank, register index, and optional property-path offset.
    pub fn new(memory_type: ERigVMMemoryType, register_index: i32, register_offset: i32) -> Self {
        Self {
            memory_type,
            register_index: if register_index < 0 {
                u16::MAX
            } else {
                register_index as u16
            },
            register_offset: if register_offset < 0 {
                u16::MAX
            } else {
                register_offset as u16
            },
        }
    }

    /// Return true when a concrete register index is bound.
    pub const fn is_valid(&self) -> bool {
        self.register_index != u16::MAX
    }

    /// Return the addressed memory bank.
    pub const fn memory_type(&self) -> ERigVMMemoryType {
        self.memory_type
    }

    /// Map the memory bank to the container slot index matching URigVM::GetContainerIndex.
    pub const fn container_index(&self) -> i32 {
        match self.memory_type {
            ERigVMMemoryType::Work | ERigVMMemoryType::External => 0,
            ERigVMMemoryType::Literal => 1,
            ERigVMMemoryType::Debug => 2,
        }
    }

    /// Return the signed register index or -1 when unset.
    pub const fn register_index(&self) -> i32 {
        if self.register_index == u16::MAX {
            -1
        } else {
            self.register_index as i32
        }
    }

    /// Return the signed register offset or -1 when unset.
    pub const fn register_offset(&self) -> i32 {
        if self.register_offset == u16::MAX {
            -1
        } else {
            self.register_offset as i32
        }
    }

    /// Compute the UE 6 operand hash combining memory type, register index, and offset.
    pub const fn type_hash(&self) -> u32 {
        let mem = match self.memory_type {
            ERigVMMemoryType::Work => 0u32,
            ERigVMMemoryType::Literal => 1u32,
            ERigVMMemoryType::External => 2u32,
            ERigVMMemoryType::Debug => 3u32,
        };
        hash_combine_u32(
            hash_combine_u32(mem, self.register_index as u32),
            self.register_offset as u32,
        )
    }

    /// Format the operand as "<MemoryType>(<RegIdx>,<RegOffset>)" matching UE 6 ToString.
    pub fn format_operand(&self) -> String {
        let prefix = match self.memory_type {
            ERigVMMemoryType::Work => "Work",
            ERigVMMemoryType::Literal => "Literal",
            ERigVMMemoryType::External => "External",
            ERigVMMemoryType::Debug => "Debug",
        };
        format!(
            "{prefix}({},{})",
            self.register_index(),
            self.register_offset()
        )
    }
}

/// Import error collector matching UE 6 FRigVMMemoryStorageImportErrorContext.
#[derive(Debug, Clone)]
pub struct FRigVMMemoryStorageImportErrorContext {
    pub log_errors: bool,
    pub num_errors: i32,
    pub messages: Vec<String>,
}

impl Default for FRigVMMemoryStorageImportErrorContext {
    /// Construct an import error context with logging enabled.
    fn default() -> Self {
        Self::new(true)
    }
}

impl FRigVMMemoryStorageImportErrorContext {
    /// Construct an import error context with configurable logging.
    pub fn new(log_errors: bool) -> Self {
        Self {
            log_errors,
            num_errors: 0,
            messages: Vec::new(),
        }
    }

    /// Record an import error message and increment the error counter.
    pub fn record_error(&mut self, message: &str) {
        if self.log_errors {
            self.messages
                .push(format!("Skipping Importing To MemoryStorage: {message}"));
        }
        self.num_errors += 1;
    }
}
