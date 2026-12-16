use crate::rig_vm_type_utils::{RIG_VM_TYPE_INDEX_NONE, TRigVMTypeIndex};

/// Pin direction in a RigVM data-flow graph matching UE 6 ERigVMPinDirection.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigVMPinDirection {
    Input,
    Output,
    IO,
    Visible,
    Hidden,
    #[default]
    Invalid,
}

/// Compiled function argument direction matching UE 6 ERigVMFunctionArgumentDirection.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigVMFunctionArgumentDirection {
    Input,
    Output,
    #[default]
    Invalid,
}

/// Argument metadata for a registered RigVM function matching FRigVMFunctionArgument.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionArgument {
    pub name: String,
    pub cpp_type: String,
    pub direction: ERigVMFunctionArgumentDirection,
    pub is_sliced: bool,
    pub is_written: bool,
}

impl FRigVMFunctionArgument {
    /// Construct a function argument with direction-derived write flag.
    pub fn new(
        name: impl Into<String>,
        cpp_type: impl Into<String>,
        direction: ERigVMFunctionArgumentDirection,
    ) -> Self {
        Self {
            name: name.into(),
            cpp_type: cpp_type.into(),
            direction,
            is_sliced: false,
            is_written: direction == ERigVMFunctionArgumentDirection::Output,
        }
    }

    /// Compare name, C++ type, and direction matching UE 6 operator==.
    pub fn matches_signature(&self, other: &Self) -> bool {
        self.name == other.name
            && self.cpp_type == other.cpp_type
            && self.direction == other.direction
    }
}

/// Execute pin descriptor matching UE 6 FRigVMExecuteArgument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMExecuteArgument {
    pub name: String,
    pub direction: ERigVMPinDirection,
    pub type_index: TRigVMTypeIndex,
}

impl Default for FRigVMExecuteArgument {
    /// Construct an invalid execute argument.
    fn default() -> Self {
        Self {
            name: String::new(),
            direction: ERigVMPinDirection::Invalid,
            type_index: RIG_VM_TYPE_INDEX_NONE,
        }
    }
}

impl FRigVMExecuteArgument {
    /// Construct a typed execute argument.
    pub fn new(
        name: impl Into<String>,
        direction: ERigVMPinDirection,
        type_index: TRigVMTypeIndex,
    ) -> Self {
        Self {
            name: name.into(),
            direction,
            type_index,
        }
    }
}

/// Registered RigVM callable descriptor matching UE 6 FRigVMFunction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMFunction {
    pub name: String,
    pub struct_name: String,
    pub module_name: String,
    pub module_relative_header_path: String,
    pub factory_name: Option<String>,
    pub execute_context_struct: String,
    pub index: i32,
    pub template_index: i32,
    pub permutation_index: i32,
    pub arguments: Vec<FRigVMFunctionArgument>,
    pub argument_type_indices: Vec<TRigVMTypeIndex>,
    pub bound: bool,
}

impl Default for FRigVMFunction {
    /// Construct an unbound placeholder function entry.
    fn default() -> Self {
        Self {
            name: String::new(),
            struct_name: String::new(),
            module_name: String::new(),
            module_relative_header_path: String::new(),
            factory_name: None,
            execute_context_struct: "FRigVMExecuteContext".to_string(),
            index: -1,
            template_index: -1,
            permutation_index: -1,
            arguments: Vec::new(),
            argument_type_indices: Vec::new(),
            bound: false,
        }
    }
}

impl FRigVMFunction {
    /// Construct a bound function entry for a struct method.
    pub fn new(
        name: impl Into<String>,
        struct_name: impl Into<String>,
        index: i32,
        arguments: Vec<FRigVMFunctionArgument>,
    ) -> Self {
        Self {
            name: name.into(),
            struct_name: struct_name.into(),
            index,
            arguments,
            bound: true,
            ..Self::default()
        }
    }

    /// Return true when this function has a non-empty name and is bound to an implementation.
    pub fn is_valid(&self) -> bool {
        !self.name.is_empty() && self.bound
    }

    /// Return the full function name such as "FRigUnit_MathFloatAdd::Execute".
    pub fn get_name(&self) -> &str {
        &self.name
    }

    /// Return the method name after "::", or empty if no scope separator is present.
    pub fn get_method_name(&self) -> &str {
        self.name.split_once("::").map_or("", |(_, method)| method)
    }

    /// Find the positional index of a named argument, if present.
    pub fn get_argument_index(&self, argument_name: &str) -> Option<usize> {
        self.arguments
            .iter()
            .position(|arg| arg.name == argument_name)
    }

    /// Resolve the argument name for an operand slot, returning "" if out of range.
    pub fn get_argument_name_for_operand_index(&self, operand_index: usize) -> &str {
        self.arguments
            .get(operand_index)
            .map_or("", |arg| arg.name.as_str())
    }

    /// Return true when this function matches a compiled-in definition in struct and arguments.
    pub fn matches_compiled_in_definition(&self, compiled_in: &Self) -> bool {
        self.struct_name == compiled_in.struct_name
            && self.arguments.len() == compiled_in.arguments.len()
            && self
                .arguments
                .iter()
                .zip(&compiled_in.arguments)
                .all(|(a, b)| a.matches_signature(b))
    }
}
