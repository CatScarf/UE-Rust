use crate::rig_vm_external_variable::{FRigVMExternalVariable, cpp_type_from_external_variable};
use crate::rig_vm_type_utils as type_utils;
use crate::rig_vm_variant::FRigVMGuid;
use std::collections::BTreeMap;

/// Property flag constants matching UE 6 EPropertyFlags used by RigVM variables.
pub const CPF_EDIT: u64 = 0x0000_0000_0000_0001;
pub const CPF_BLUEPRINT_VISIBLE: u64 = 0x0000_0000_0000_0004;
pub const CPF_BLUEPRINT_READ_ONLY: u64 = 0x0000_0000_0000_0008;
pub const CPF_DISABLE_EDIT_ON_INSTANCE: u64 = 0x0000_0000_0001_0000;
pub const CPF_INTERP: u64 = 0x0000_0000_0000_0020;

/// Property bag scalar/object value types matching UE 6 EPropertyBagPropertyType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum EPropertyBagPropertyType {
    #[default]
    None,
    Bool,
    Byte,
    Int32,
    UInt32,
    Int64,
    UInt64,
    Float,
    Double,
    Name,
    String,
    Text,
    Struct,
    Enum,
    Class,
    Object,
}

/// Property bag container wrappers matching UE 6 EPropertyBagContainerType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum EPropertyBagContainerType {
    #[default]
    None,
    Array,
    Set,
}

/// Property bag field descriptor matching FPropertyBagPropertyDesc.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMPropertyBagDesc {
    pub id: FRigVMGuid,
    pub name: String,
    pub value_type: EPropertyBagPropertyType,
    pub value_type_object: Option<type_utils::FRigVMTypeObject>,
    pub container_types: Vec<EPropertyBagContainerType>,
    pub property_flags: u64,
    pub metadata: BTreeMap<String, String>,
}

/// Property description emitted for RigVM memory storage generation.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMPropertyDescription {
    pub guid: FRigVMGuid,
    pub name: String,
    pub cpp_type: String,
    pub cpp_type_object: Option<type_utils::FRigVMTypeObject>,
    pub default_value: String,
    pub property_flags: u64,
    pub metadata: BTreeMap<String, String>,
    pub allow_spaces_in_name: bool,
}

impl FRigVMPropertyDescription {
    /// Return true when this property description carries a non-empty name and type.
    pub fn is_valid(&self) -> bool {
        !self.name.is_empty() && !self.cpp_type.is_empty()
    }
}

/// Graph variable descriptor matching UE 6 FRigVMGraphVariableDescription.
#[derive(Debug, Clone)]
pub struct FRigVMGraphVariableDescription {
    pub guid: FRigVMGuid,
    pub name: String,
    pub cpp_type: String,
    pub cpp_type_object: Option<type_utils::FRigVMTypeObject>,
    pub cpp_type_object_path: String,
    pub default_value: String,
    pub category: String,
    pub tooltip: String,
    pub exposed_on_spawn: bool,
    pub expose_to_cinematics: bool,
    pub is_public: bool,
    pub is_private: bool,
}

impl Default for FRigVMGraphVariableDescription {
    /// Construct a default private graph variable matching UE 6 member initializers.
    fn default() -> Self {
        Self {
            guid: FRigVMGuid::default(),
            name: String::new(),
            cpp_type: String::new(),
            cpp_type_object: None,
            cpp_type_object_path: String::new(),
            default_value: String::new(),
            category: String::new(),
            tooltip: String::new(),
            exposed_on_spawn: false,
            expose_to_cinematics: false,
            is_public: false,
            is_private: true,
        }
    }
}

impl PartialEq for FRigVMGraphVariableDescription {
    /// Match UE 6 equality: compare by GUID when both are valid, otherwise by name.
    fn eq(&self, other: &Self) -> bool {
        if self.guid.is_valid() && other.guid.is_valid() {
            self.guid == other.guid
        } else {
            self.name == other.name
        }
    }
}

impl Eq for FRigVMGraphVariableDescription {}

impl FRigVMGraphVariableDescription {
    /// Convert this graph variable description into an unbound external variable.
    pub fn to_external_variable(&self) -> FRigVMExternalVariable {
        external_variable_from_rig_vm_variable_description(self)
    }

    /// Update the C++ type, type object, and cached object path.
    pub fn change_type(
        &mut self,
        cpp_type: impl Into<String>,
        cpp_type_object: Option<type_utils::FRigVMTypeObject>,
    ) -> bool {
        self.cpp_type = cpp_type.into();
        self.cpp_type_object_path = cpp_type_object
            .as_ref()
            .map_or_else(String::new, |obj| obj.path_name.clone());
        self.cpp_type_object = cpp_type_object;
        true
    }
}

/// Convert a graph variable description into an external variable matching UE 6 RigVMVariableUtils.
pub fn external_variable_from_rig_vm_variable_description(
    desc: &FRigVMGraphVariableDescription,
) -> FRigVMExternalVariable {
    let mut cpp_type_name = desc.cpp_type.clone();
    if let Some(ref obj) = desc.cpp_type_object
        && obj.kind == type_utils::ERigVMTypeObjectKind::Enum
    {
        cpp_type_name = obj.name.clone();
        if type_utils::is_array_type(&desc.cpp_type) {
            cpp_type_name = type_utils::array_type_from_base_type(&cpp_type_name);
        }
    }
    FRigVMExternalVariable::make_from_cpp_type(
        desc.guid,
        desc.name.clone(),
        &cpp_type_name,
        desc.cpp_type_object.clone(),
        desc.is_public,
        false,
    )
}

/// Build a graph variable description from a property bag descriptor.
pub fn variable_description_from_property_desc(
    prop_desc: &FRigVMPropertyBagDesc,
) -> FRigVMGraphVariableDescription {
    let mut variable = FRigVMGraphVariableDescription {
        name: prop_desc
            .metadata
            .get("DisplayName")
            .filter(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| prop_desc.name.clone()),
        guid: prop_desc.id,
        ..FRigVMGraphVariableDescription::default()
    };

    let base_type = match prop_desc.value_type {
        EPropertyBagPropertyType::Bool => type_utils::BOOL_TYPE.to_string(),
        EPropertyBagPropertyType::Byte => type_utils::UINT8_TYPE.to_string(),
        EPropertyBagPropertyType::Int32 => type_utils::INT32_TYPE.to_string(),
        EPropertyBagPropertyType::UInt32 => type_utils::UINT32_TYPE.to_string(),
        EPropertyBagPropertyType::Int64 => type_utils::INT64_TYPE.to_string(),
        EPropertyBagPropertyType::UInt64 => type_utils::UINT64_TYPE.to_string(),
        EPropertyBagPropertyType::Float => type_utils::FLOAT_TYPE.to_string(),
        EPropertyBagPropertyType::Double => type_utils::DOUBLE_TYPE.to_string(),
        EPropertyBagPropertyType::Name => type_utils::FNAME_TYPE.to_string(),
        EPropertyBagPropertyType::String => type_utils::FSTRING_TYPE.to_string(),
        EPropertyBagPropertyType::Text => type_utils::FTEXT_TYPE.to_string(),
        EPropertyBagPropertyType::Struct => prop_desc
            .value_type_object
            .as_ref()
            .map_or_else(String::new, type_utils::get_unique_struct_type_name),
        EPropertyBagPropertyType::Enum => prop_desc
            .value_type_object
            .as_ref()
            .map_or_else(String::new, type_utils::cpp_type_from_enum),
        EPropertyBagPropertyType::Class => prop_desc
            .value_type_object
            .as_ref()
            .map_or_else(String::new, |o| {
                type_utils::cpp_type_from_object(o, type_utils::EClassArgType::AsClass)
            }),
        EPropertyBagPropertyType::Object => prop_desc
            .value_type_object
            .as_ref()
            .map_or_else(String::new, |o| {
                type_utils::cpp_type_from_object(o, type_utils::EClassArgType::AsObject)
            }),
        EPropertyBagPropertyType::None => String::new(),
    };
    variable.cpp_type = base_type;
    for container in &prop_desc.container_types {
        if *container == EPropertyBagContainerType::Array {
            variable.cpp_type = type_utils::array_type_from_base_type(&variable.cpp_type);
        }
    }
    if let Some(ref obj) = prop_desc.value_type_object {
        variable.cpp_type_object_path = obj.path_name.clone();
        variable.cpp_type_object = Some(obj.clone());
    }
    if let Some(tip) = prop_desc.metadata.get("Tooltip") {
        variable.tooltip = tip.clone();
    }
    if let Some(v) = prop_desc.metadata.get("ExposeOnSpawn") {
        variable.exposed_on_spawn = v == "true";
    }
    if let Some(v) = prop_desc.metadata.get("Private") {
        variable.is_private = v == "true";
    }
    if let Some(cat) = prop_desc.metadata.get("Category") {
        variable.category = cat.clone();
    }
    if (prop_desc.property_flags & CPF_INTERP) != 0 {
        variable.expose_to_cinematics = true;
    }
    if (prop_desc.property_flags & CPF_DISABLE_EDIT_ON_INSTANCE) == 0 {
        variable.is_public = true;
    }
    variable
}

/// Build a property description from a graph variable description.
pub fn property_description_from_variable_description(
    variable: &FRigVMGraphVariableDescription,
    allow_spaces_in_name: bool,
) -> FRigVMPropertyDescription {
    let mut flags = CPF_EDIT | CPF_BLUEPRINT_VISIBLE | CPF_DISABLE_EDIT_ON_INSTANCE;
    if variable.is_public {
        flags &= !CPF_DISABLE_EDIT_ON_INSTANCE;
    }
    if variable.expose_to_cinematics {
        flags |= CPF_INTERP;
    }
    let mut metadata = BTreeMap::new();
    metadata.insert("Tooltip".to_string(), variable.tooltip.clone());
    metadata.insert("Category".to_string(), variable.category.clone());
    metadata.insert(
        "ExposeOnSpawn".to_string(),
        if variable.exposed_on_spawn {
            "true".to_string()
        } else {
            "false".to_string()
        },
    );
    metadata.insert(
        "Private".to_string(),
        if variable.is_private {
            "true".to_string()
        } else {
            "false".to_string()
        },
    );
    FRigVMPropertyDescription {
        guid: variable.guid,
        name: variable.name.clone(),
        cpp_type: variable.cpp_type.clone(),
        cpp_type_object: variable.cpp_type_object.clone(),
        default_value: variable.default_value.clone(),
        property_flags: flags,
        metadata,
        allow_spaces_in_name,
    }
}

/// Build a property description from a bound or unbound external variable.
pub fn property_description_from_external_variable(
    variable: &FRigVMExternalVariable,
    allow_spaces_in_name: bool,
) -> FRigVMPropertyDescription {
    let Some((cpp_type, cpp_type_object)) = cpp_type_from_external_variable(variable) else {
        return FRigVMPropertyDescription::default();
    };
    let mut flags = CPF_EDIT | CPF_BLUEPRINT_VISIBLE;
    if !variable.def.is_public {
        flags |= CPF_DISABLE_EDIT_ON_INSTANCE;
    }
    if variable.def.is_read_only {
        flags |= CPF_BLUEPRINT_READ_ONLY;
    }
    FRigVMPropertyDescription {
        guid: variable.def.guid,
        name: variable.def.name.clone(),
        cpp_type,
        cpp_type_object,
        default_value: String::new(),
        property_flags: flags,
        metadata: BTreeMap::new(),
        allow_spaces_in_name,
    }
}
