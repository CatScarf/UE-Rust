use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};
use std::collections::BTreeMap;

/// Typed console variable value matching Unreal IConsoleVariable accessors.
#[derive(Debug, Clone, PartialEq)]
pub enum FRigVMConsoleVariableValue {
    Bool(bool),
    Int(i32),
    Float(f32),
    String(String),
}

impl FRigVMConsoleVariableValue {
    /// Convert this console variable to a boolean matching IConsoleVariable::GetBool.
    pub fn as_bool(&self) -> bool {
        match self {
            Self::Bool(v) => *v,
            Self::Int(v) => *v != 0,
            Self::Float(v) => *v != 0.0,
            Self::String(s) => s.eq_ignore_ascii_case("true") || s == "1",
        }
    }

    /// Convert this console variable to i32 matching IConsoleVariable::GetInt.
    pub fn as_int(&self) -> i32 {
        match self {
            Self::Bool(v) => i32::from(*v),
            Self::Int(v) => *v,
            Self::Float(v) => *v as i32,
            Self::String(s) => s.trim().parse::<i32>().unwrap_or(0),
        }
    }

    /// Convert this console variable to f32 matching IConsoleVariable::GetFloat.
    pub fn as_float(&self) -> f32 {
        match self {
            Self::Bool(v) => {
                if *v {
                    1.0
                } else {
                    0.0
                }
            }
            Self::Int(v) => *v as f32,
            Self::Float(v) => *v,
            Self::String(s) => s.trim().parse::<f32>().unwrap_or(0.0),
        }
    }

    /// Convert this console variable to a string matching IConsoleVariable::GetString.
    pub fn as_string(&self) -> String {
        match self {
            Self::Bool(v) => {
                if *v {
                    "1".to_string()
                } else {
                    "0".to_string()
                }
            }
            Self::Int(v) => v.to_string(),
            Self::Float(v) => format!("{v}"),
            Self::String(s) => s.clone(),
        }
    }
}

/// In-memory console variable registry backing RigVM CVar nodes.
#[derive(Debug, Default, Clone)]
pub struct FRigVMConsoleVariableStore {
    variables: BTreeMap<String, FRigVMConsoleVariableValue>,
}

impl FRigVMConsoleVariableStore {
    /// Insert or update a console variable by name.
    pub fn set(&mut self, name: impl Into<String>, value: FRigVMConsoleVariableValue) {
        self.variables.insert(name.into(), value);
    }

    /// Look up a console variable by exact name.
    pub fn find(&self, name: &str) -> Option<&FRigVMConsoleVariableValue> {
        self.variables.get(name)
    }
}

/// Cached lookup state matching UE 6 FRigVMFunction_GetConsoleVariableWorkData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigVMFunctionGetConsoleVariableWorkData {
    pub cached_name: String,
    pub cached_value: Option<FRigVMConsoleVariableValue>,
}

/// Shared lookup helper matching UE 6 FRigVMFunction_GetConsoleVariableBase::FindConsoleVariable.
pub fn find_console_variable<'a>(
    name: &str,
    store: &'a FRigVMConsoleVariableStore,
    work_data: &'a mut FRigVMFunctionGetConsoleVariableWorkData,
    log: Option<&mut FRigVMLog>,
) -> Option<&'a FRigVMConsoleVariableValue> {
    if work_data.cached_value.is_some() && work_data.cached_name == name {
        return work_data.cached_value.as_ref();
    }
    if name.is_empty() || name.eq_ignore_ascii_case("None") {
        return None;
    }
    work_data.cached_name = name.to_string();
    work_data.cached_value = store.find(name).cloned();
    if work_data.cached_value.is_none()
        && let Some(vm_log) = log
    {
        vm_log.report(
            FRigVMLogSettings::new(ERigVMLogSeverity::Error, false),
            "GetConsoleVariable",
            0,
            &format!("Console variable '{name}' could not be found."),
        );
    }
    work_data.cached_value.as_ref()
}

/// Console variable bool reader matching UE 6 FRigVMFunction_GetConsoleVariableBool.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigVMFunctionGetConsoleVariableBool {
    pub name: String,
    pub work_data: FRigVMFunctionGetConsoleVariableWorkData,
    pub value: bool,
}

impl FRigVMFunctionGetConsoleVariableBool {
    /// Resolve and read the boolean console variable value.
    pub fn execute(&mut self, store: &FRigVMConsoleVariableStore, log: Option<&mut FRigVMLog>) {
        self.value = find_console_variable(&self.name, store, &mut self.work_data, log)
            .is_some_and(FRigVMConsoleVariableValue::as_bool);
    }
}

/// Console variable integer reader matching UE 6 FRigVMFunction_GetConsoleVariableInt.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigVMFunctionGetConsoleVariableInt {
    pub name: String,
    pub work_data: FRigVMFunctionGetConsoleVariableWorkData,
    pub value: i32,
}

impl FRigVMFunctionGetConsoleVariableInt {
    /// Resolve and read the integer console variable value.
    pub fn execute(&mut self, store: &FRigVMConsoleVariableStore, log: Option<&mut FRigVMLog>) {
        self.value = find_console_variable(&self.name, store, &mut self.work_data, log)
            .map_or(0, FRigVMConsoleVariableValue::as_int);
    }
}

/// Console variable float reader matching UE 6 FRigVMFunction_GetConsoleVariableFloat.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigVMFunctionGetConsoleVariableFloat {
    pub name: String,
    pub work_data: FRigVMFunctionGetConsoleVariableWorkData,
    pub value: f32,
}

impl FRigVMFunctionGetConsoleVariableFloat {
    /// Resolve and read the floating-point console variable value.
    pub fn execute(&mut self, store: &FRigVMConsoleVariableStore, log: Option<&mut FRigVMLog>) {
        self.value = find_console_variable(&self.name, store, &mut self.work_data, log)
            .map_or(0.0, FRigVMConsoleVariableValue::as_float);
    }
}

/// Console variable string reader matching UE 6 FRigVMFunction_GetConsoleVariableString.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigVMFunctionGetConsoleVariableString {
    pub name: String,
    pub work_data: FRigVMFunctionGetConsoleVariableWorkData,
    pub value: String,
}

impl FRigVMFunctionGetConsoleVariableString {
    /// Resolve and read the string console variable value.
    pub fn execute(&mut self, store: &FRigVMConsoleVariableStore, log: Option<&mut FRigVMLog>) {
        self.value = find_console_variable(&self.name, store, &mut self.work_data, log)
            .map_or_else(String::new, FRigVMConsoleVariableValue::as_string);
    }
}
