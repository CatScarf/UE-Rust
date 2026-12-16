use crate::FRigVMValue;
use crate::rig_vm_property_utils::get_property_hash_stable;
use crate::rig_vm_type_utils as type_utils;
use crate::rig_vm_variant::FRigVMGuid;

/// External variable metadata descriptor matching UE 6 FRigVMExternalVariableDef.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMExternalVariableDef {
    pub guid: FRigVMGuid,
    pub name: String,
    pub base_cpp_type: String,
    pub cpp_type_object: Option<type_utils::FRigVMTypeObject>,
    pub is_array: bool,
    pub is_public: bool,
    pub is_read_only: bool,
}

impl FRigVMExternalVariableDef {
    /// Return true when both name and base C++ type are non-empty.
    pub fn is_valid(&self) -> bool {
        !self.name.is_empty()
            && !self.name.eq_ignore_ascii_case("None")
            && !self.base_cpp_type.is_empty()
            && !self.base_cpp_type.eq_ignore_ascii_case("None")
    }

    /// Return the extended C++ type, wrapping base_cpp_type in TArray<...> when is_array is true.
    pub fn get_extended_cpp_type(&self) -> String {
        if self.is_array {
            type_utils::array_type_from_base_type(&self.base_cpp_type)
        } else {
            self.base_cpp_type.clone()
        }
    }

    /// Compare base type, array flag, and type object with another definition.
    pub fn is_same_type(&self, other: &Self) -> bool {
        self.base_cpp_type == other.base_cpp_type
            && self.is_array == other.is_array
            && self.cpp_type_object == other.cpp_type_object
    }

    /// Validate that base_cpp_type is not an array and carries a type object when required.
    pub fn check_cpp_type_integrity(&self) -> Result<(), String> {
        if self.base_cpp_type.is_empty() {
            return Ok(());
        }
        if type_utils::is_array_type(&self.base_cpp_type) {
            return Err(format!(
                "External variable '{}' base type '{}' must not be an array",
                self.name, self.base_cpp_type
            ));
        }
        if type_utils::requires_cpp_type_object(&self.base_cpp_type)
            && self.cpp_type_object.is_none()
        {
            return Err(format!(
                "External variable '{}' type '{}' requires a type object",
                self.name, self.base_cpp_type
            ));
        }
        Ok(())
    }
}

/// External variable binding matching UE 6 FRigVMExternalVariable.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigVMExternalVariable {
    pub def: FRigVMExternalVariableDef,
    pub value: Option<FRigVMValue>,
}

impl FRigVMExternalVariable {
    /// Construct an external variable from a C++ type string and optional type object.
    pub fn make_from_cpp_type(
        guid: FRigVMGuid,
        name: impl Into<String>,
        cpp_type: &str,
        cpp_type_object: Option<type_utils::FRigVMTypeObject>,
        is_public: bool,
        is_read_only: bool,
    ) -> Self {
        if cpp_type.starts_with("TMap<") {
            return Self::default();
        }
        let is_array = type_utils::is_array_type(cpp_type);
        let mut base_cpp_type = if is_array {
            type_utils::base_type_from_array_type(cpp_type)
        } else {
            cpp_type.to_string()
        };
        if let Some(ref obj) = cpp_type_object {
            base_cpp_type =
                type_utils::cpp_type_from_object(obj, type_utils::EClassArgType::AsObject);
        }
        Self {
            def: FRigVMExternalVariableDef {
                guid,
                name: name.into(),
                base_cpp_type,
                cpp_type_object,
                is_array,
                is_public,
                is_read_only,
            },
            value: None,
        }
    }

    /// Construct an external variable from a C++ type path, rejecting nested arrays and classes.
    pub fn make_from_cpp_type_path(
        guid: FRigVMGuid,
        name: &str,
        cpp_type_path: &str,
        resolver: Option<&type_utils::FRigVMUserDefinedTypeResolver>,
        is_public: bool,
        is_read_only: bool,
    ) -> Result<Self, String> {
        let base_path = if type_utils::is_array_type(cpp_type_path) {
            type_utils::base_type_from_array_type(cpp_type_path)
        } else {
            cpp_type_path.to_string()
        };
        if type_utils::is_array_type(&base_path) {
            return Err(format!(
                "Cannot make variable '{name}': nested array type '{cpp_type_path}' is not supported"
            ));
        }
        if type_utils::is_uclass_type(&base_path) {
            return Err(format!(
                "Cannot make variable '{name}': class reference type '{cpp_type_path}' is not supported"
            ));
        }
        let is_path = base_path.contains('/');
        let type_obj = resolver.and_then(|r| r.get_type_object_by_name(&base_path).cloned());
        if type_obj.is_none() && (is_path || type_utils::requires_cpp_type_object(&base_path)) {
            return Err(format!(
                "Cannot make variable '{name}': type '{cpp_type_path}' does not resolve to a type object"
            ));
        }
        Ok(Self::make_from_cpp_type(
            guid,
            name,
            cpp_type_path,
            type_obj,
            is_public,
            is_read_only,
        ))
    }

    /// Return true when the definition is valid and either memory is bound or null is allowed.
    pub fn is_valid(&self, allow_null_value: bool) -> bool {
        self.def.is_valid() && (allow_null_value || self.value.is_some())
    }

    /// Return the stable hash of the bound runtime value, or 0 when unbound.
    pub fn value_hash(&self) -> u32 {
        self.value.as_ref().map_or(0, get_property_hash_stable)
    }

    /// Return the object path name of the associated type object, or an empty string.
    pub fn cpp_type_object_path_name(&self) -> &str {
        self.def
            .cpp_type_object
            .as_ref()
            .map_or("", |obj| obj.path_name.as_str())
    }

    /// Merge an external variable into an output list if valid and not already present by name.
    pub fn merge_external_variable(out_variables: &mut Vec<Self>, variable: Self) {
        if !variable.is_valid(true) {
            return;
        }
        if out_variables
            .iter()
            .any(|existing| existing.def.name == variable.def.name)
        {
            return;
        }
        out_variables.push(variable);
    }
}

/// Extract definitions from a slice of external variables matching GetExternalVariableDefs.
pub fn get_external_variable_defs(
    variables: &[FRigVMExternalVariable],
) -> Vec<FRigVMExternalVariableDef> {
    variables.iter().map(|v| v.def.clone()).collect()
}

/// Resolve C++ type string and type object from an external variable matching CPPTypeFromExternalVariable.
pub fn cpp_type_from_external_variable(
    variable: &FRigVMExternalVariable,
) -> Option<(String, Option<type_utils::FRigVMTypeObject>)> {
    let mut prefix = if variable.def.is_array {
        "TArray<".to_string()
    } else {
        String::new()
    };
    let mut suffix = if variable.def.is_array {
        ">".to_string()
    } else {
        String::new()
    };
    let base = variable.def.base_cpp_type.as_str();
    match base {
        type_utils::BOOL_TYPE
        | type_utils::INT32_TYPE
        | type_utils::FLOAT_TYPE
        | type_utils::DOUBLE_TYPE
        | type_utils::FNAME_TYPE
        | type_utils::FSTRING_TYPE => Some((format!("{prefix}{base}{suffix}"), None)),
        _ => {
            let obj = variable.def.cpp_type_object.as_ref()?;
            match obj.kind {
                type_utils::ERigVMTypeObjectKind::ScriptStruct
                | type_utils::ERigVMTypeObjectKind::UserDefinedStruct => {
                    let name = type_utils::get_unique_struct_type_name(obj);
                    Some((format!("{prefix}{name}{suffix}"), Some(obj.clone())))
                }
                type_utils::ERigVMTypeObjectKind::Enum => {
                    Some((format!("{prefix}{}{suffix}", obj.name), Some(obj.clone())))
                }
                type_utils::ERigVMTypeObjectKind::Class => {
                    prefix.push_str("TObjectPtr<U");
                    suffix.push('>');
                    Some((format!("{prefix}{}{suffix}", obj.name), Some(obj.clone())))
                }
                _ => None,
            }
        }
    }
}
