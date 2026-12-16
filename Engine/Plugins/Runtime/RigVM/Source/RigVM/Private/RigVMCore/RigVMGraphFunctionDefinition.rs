use crate::ERigVMMemoryType;
use crate::rig_vm_external_variable::FRigVMExternalVariable;
use crate::rig_vm_function::ERigVMPinDirection;
use crate::rig_vm_memory_common::FRigVMCommonOperand;
use crate::rig_vm_node_layout::FRigVMNodeLayout;
use crate::rig_vm_type_utils as type_utils;
use crate::rig_vm_variable_description::FRigVMPropertyDescription;
use crate::rig_vm_variant::{FRigVMLinearColor, hash_combine_u32, hash_str_u32};
use std::collections::BTreeMap;

/// Identifier locating a RigVM graph function within a host asset matching FRigVMGraphFunctionIdentifier.
#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FRigVMGraphFunctionIdentifier {
    pub library_node_path: String,
    pub host_object_path: String,
}

impl FRigVMGraphFunctionIdentifier {
    /// Construct a graph function identifier from library node path and host path.
    pub fn new(library_node_path: impl Into<String>, host_object_path: impl Into<String>) -> Self {
        Self {
            library_node_path: library_node_path.into(),
            host_object_path: host_object_path.into(),
        }
    }

    /// Return true when both library node path and host path are populated.
    pub fn is_valid(&self) -> bool {
        !self.library_node_path.is_empty() && !self.host_object_path.is_empty()
    }

    /// Extract the leaf function name from library_node_path.
    pub fn get_function_name(&self) -> &str {
        self.library_node_path
            .rsplit_once('|')
            .or_else(|| self.library_node_path.rsplit_once('.'))
            .map_or(self.library_node_path.as_str(), |(_, name)| name)
    }
}

/// Property descriptor inside compiled function metadata matching FRigVMFunctionCompilationPropertyDescription.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionCompilationPropertyDescription {
    pub name: String,
    pub cpp_type: String,
    pub cpp_type_object_path: String,
    pub default_value: String,
}

impl FRigVMFunctionCompilationPropertyDescription {
    /// Compute the deterministic hash omitting pointer values matching UE 6 GetTypeHash.
    pub fn type_hash(&self) -> u32 {
        let h = hash_str_u32(&self.name);
        let h = hash_combine_u32(h, hash_str_u32(&self.cpp_type));
        hash_combine_u32(h, hash_str_u32(&self.default_value))
    }

    /// Convert to a runtime property description for property-bag allocation.
    pub fn to_property_description(&self) -> FRigVMPropertyDescription {
        FRigVMPropertyDescription {
            name: self.name.clone(),
            cpp_type: self.cpp_type.clone(),
            default_value: self.default_value.clone(),
            ..FRigVMPropertyDescription::default()
        }
    }
}

/// Compiled property path entry matching UE 6 FRigVMFunctionCompilationPropertyPath.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionCompilationPropertyPath {
    pub property_index: i32,
    pub head_cpp_type: String,
    pub segment_path: String,
}

impl Default for FRigVMFunctionCompilationPropertyPath {
    /// Construct an invalid property path with -1 property index.
    fn default() -> Self {
        Self {
            property_index: -1,
            head_cpp_type: String::new(),
            segment_path: String::new(),
        }
    }
}

impl FRigVMFunctionCompilationPropertyPath {
    /// Compute the UE 6 property path hash.
    pub fn type_hash(&self) -> u32 {
        let h = hash_combine_u32(
            self.property_index as u32,
            hash_str_u32(&self.head_cpp_type),
        );
        hash_combine_u32(h, hash_str_u32(&self.segment_path))
    }
}

/// Compiled bytecode and memory schema for a RigVM graph function matching FRigVMFunctionCompilationData.
#[derive(Debug, Default, Clone)]
pub struct FRigVMFunctionCompilationData {
    pub byte_code_bytes: Vec<u8>,
    pub instruction_count: usize,
    pub function_names: Vec<String>,
    pub work_property_descriptions: Vec<FRigVMFunctionCompilationPropertyDescription>,
    pub work_property_path_descriptions: Vec<FRigVMFunctionCompilationPropertyPath>,
    pub literal_property_descriptions: Vec<FRigVMFunctionCompilationPropertyDescription>,
    pub literal_property_path_descriptions: Vec<FRigVMFunctionCompilationPropertyPath>,
    pub debug_property_descriptions: Vec<FRigVMFunctionCompilationPropertyDescription>,
    pub debug_property_path_descriptions: Vec<FRigVMFunctionCompilationPropertyPath>,
    pub external_property_descriptions: Vec<FRigVMFunctionCompilationPropertyDescription>,
    pub external_property_path_descriptions: Vec<FRigVMFunctionCompilationPropertyPath>,
    pub external_register_index_to_variable: BTreeMap<i32, String>,
    pub operands: BTreeMap<String, FRigVMCommonOperand>,
    pub interface_operands: BTreeMap<String, FRigVMCommonOperand>,
    pub hash: u32,
    pub encountered_suppressed_errors: bool,
}

impl FRigVMFunctionCompilationData {
    /// Return true when this compilation payload carries a non-zero hash.
    pub const fn is_valid(&self) -> bool {
        self.hash != 0
    }

    /// Return true when compilation encountered suppressed errors requiring recompilation.
    pub const fn requires_recompilation(&self) -> bool {
        self.encountered_suppressed_errors
    }

    /// Clear all compiled instructions, properties, maps, and hash state.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Return whether this function may execute as a standalone callable (no external variables).
    pub fn supports_callable(&self) -> bool {
        self.external_property_descriptions.is_empty()
            && self.external_register_index_to_variable.is_empty()
    }

    /// Return the property descriptions for a given memory bank.
    pub fn get_property_descriptions(
        &self,
        memory_type: ERigVMMemoryType,
    ) -> &[FRigVMFunctionCompilationPropertyDescription] {
        match memory_type {
            ERigVMMemoryType::Work => &self.work_property_descriptions,
            ERigVMMemoryType::Literal => &self.literal_property_descriptions,
            ERigVMMemoryType::Debug => &self.debug_property_descriptions,
            ERigVMMemoryType::External => &self.external_property_descriptions,
        }
    }

    /// Return the property path descriptions for a given memory bank.
    pub fn get_property_path_descriptions(
        &self,
        memory_type: ERigVMMemoryType,
    ) -> &[FRigVMFunctionCompilationPropertyPath] {
        match memory_type {
            ERigVMMemoryType::Work => &self.work_property_path_descriptions,
            ERigVMMemoryType::Literal => &self.literal_property_path_descriptions,
            ERigVMMemoryType::Debug => &self.debug_property_path_descriptions,
            ERigVMMemoryType::External => &self.external_property_path_descriptions,
        }
    }

    /// Compute a deterministic hash over all sorted maps and descriptions matching UE 6.
    pub fn compute_deterministic_hash(&self) -> u32 {
        let mut h = hash_combine_u32(
            self.instruction_count as u32,
            self.byte_code_bytes.len() as u32,
        );
        for name in &self.function_names {
            h = hash_combine_u32(h, hash_str_u32(name));
        }
        for list in [
            &self.work_property_descriptions,
            &self.literal_property_descriptions,
            &self.debug_property_descriptions,
            &self.external_property_descriptions,
        ] {
            for desc in list {
                h = hash_combine_u32(h, desc.type_hash());
            }
        }
        for list in [
            &self.work_property_path_descriptions,
            &self.literal_property_path_descriptions,
            &self.debug_property_path_descriptions,
            &self.external_property_path_descriptions,
        ] {
            for path in list {
                h = hash_combine_u32(h, path.type_hash());
            }
        }
        for (&idx, var) in &self.external_register_index_to_variable {
            h = hash_combine_u32(h, idx as u32);
            h = hash_combine_u32(h, hash_str_u32(var));
        }
        for (k, op) in &self.operands {
            h = hash_combine_u32(h, hash_str_u32(k));
            h = hash_combine_u32(h, op.type_hash());
        }
        for (k, op) in &self.interface_operands {
            h = hash_combine_u32(h, hash_str_u32(k));
            h = hash_combine_u32(h, op.type_hash());
        }
        h
    }
}

/// Public argument descriptor on a RigVM graph function matching FRigVMGraphFunctionArgument.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMGraphFunctionArgument {
    pub name: String,
    pub display_name: String,
    pub cpp_type: String,
    pub cpp_type_object_path: String,
    pub is_array: bool,
    pub direction: ERigVMPinDirection,
    pub default_value: String,
    pub is_const: bool,
    pub path_to_tooltip: BTreeMap<String, String>,
}

/// Public header describing a RigVM graph function matching FRigVMGraphFunctionHeader.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigVMGraphFunctionHeader {
    pub library_pointer: FRigVMGraphFunctionIdentifier,
    pub name: String,
    pub node_title: String,
    pub node_color: FRigVMLinearColor,
    pub tooltip: String,
    pub description: String,
    pub category: String,
    pub keywords: String,
    pub arguments: Vec<FRigVMGraphFunctionArgument>,
    pub dependencies: BTreeMap<FRigVMGraphFunctionIdentifier, u32>,
    pub external_variables: Vec<FRigVMExternalVariable>,
    pub layout: FRigVMNodeLayout,
}

impl FRigVMGraphFunctionHeader {
    /// Return true when the header carries a valid library pointer and function name.
    pub fn is_valid(&self) -> bool {
        self.library_pointer.is_valid() && !self.name.is_empty()
    }

    /// Return the stable header hash string matching FRigVMGraphFunctionHeader::GetHash.
    pub fn header_hash_name(&self) -> String {
        format!("{}:{}", self.library_pointer.host_object_path, self.name)
    }

    /// Return true when any argument uses a TArray C++ type.
    pub fn has_array_arguments(&self) -> bool {
        self.arguments
            .iter()
            .any(|arg| arg.is_array || type_utils::is_array_type(&arg.cpp_type))
    }
}

/// Stored graph function header and compilation payload matching FRigVMGraphFunctionData.
#[derive(Debug, Default, Clone)]
pub struct FRigVMGraphFunctionData {
    pub header: FRigVMGraphFunctionHeader,
    pub compilation_data: FRigVMFunctionCompilationData,
    pub serialized_collapsed_node: String,
}

impl FRigVMGraphFunctionData {
    /// Clear the compiled payload while keeping the function header intact.
    pub fn clear_compilation_data(&mut self) {
        self.compilation_data.reset();
    }

    /// Recompute and store the deterministic compilation hash.
    pub fn refresh_compilation_hash(&mut self) -> u32 {
        self.compilation_data.hash = self.compilation_data.compute_deterministic_hash();
        self.compilation_data.hash
    }
}
