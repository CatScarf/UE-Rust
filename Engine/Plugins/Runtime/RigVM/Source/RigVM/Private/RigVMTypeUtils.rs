use crate::rig_vm_module::supports_uobjects;
use crate::rig_vm_string_utils::join_two;
use crate::rig_vm_unknown_type::FRigVMUnknownType;
use crate::rig_vm_variant::{FRigVMGuid, hash_str_u32};
use std::collections::BTreeMap;

/// Type index stored in FRigVMRegistry matching UE 6 TRigVMTypeIndex.
pub type TRigVMTypeIndex = i32;

/// Sentinel index for an unresolved RigVM type matching INDEX_NONE.
pub const RIG_VM_TYPE_INDEX_NONE: TRigVMTypeIndex = -1;

pub const TARRAY_PREFIX: &str = "TArray<";
pub const TOBJECT_PTR_PREFIX: &str = "TObjectPtr<";
pub const TSUBCLASS_OF_PREFIX: &str = "TSubclassOf<";
pub const TSCRIPT_INTERFACE_PREFIX: &str = "TScriptInterface<";

pub const BOOL_TYPE: &str = "bool";
pub const FLOAT_TYPE: &str = "float";
pub const DOUBLE_TYPE: &str = "double";
pub const INT_TYPE: &str = "int";
pub const INT32_TYPE: &str = "int32";
pub const INT64_TYPE: &str = "int64";
pub const UINT8_TYPE: &str = "uint8";
pub const UINT32_TYPE: &str = "uint32";
pub const UINT64_TYPE: &str = "uint64";
pub const FNAME_TYPE: &str = "FName";
pub const FSTRING_TYPE: &str = "FString";
pub const FTEXT_TYPE: &str = "FText";
pub const BOOL_ARRAY_TYPE: &str = "TArray<bool>";
pub const FLOAT_ARRAY_TYPE: &str = "TArray<float>";
pub const DOUBLE_ARRAY_TYPE: &str = "TArray<double>";
pub const INT32_ARRAY_TYPE: &str = "TArray<int32>";
pub const UINT32_ARRAY_TYPE: &str = "TArray<uint32>";
pub const UINT8_ARRAY_TYPE: &str = "TArray<uint8>";
pub const FNAME_ARRAY_TYPE: &str = "TArray<FName>";
pub const FSTRING_ARRAY_TYPE: &str = "TArray<FString>";
pub const FTEXT_ARRAY_TYPE: &str = "TArray<FText>";

/// Differentiates class reference arguments from object instance arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EClassArgType {
    AsClass,
    AsObject,
}

/// Reflection kind for a RigVM C++ type object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ERigVMTypeObjectKind {
    ScriptStruct,
    UserDefinedStruct,
    Enum,
    Class,
    Interface,
    Object,
}

/// Lightweight reflected descriptor standing in for UObject* CPPTypeObject in RigVM.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FRigVMTypeObject {
    pub kind: ERigVMTypeObjectKind,
    pub name: String,
    pub package_name: String,
    pub path_name: String,
    pub cpp_prefix: String,
    pub cpp_type: String,
    pub custom_guid: FRigVMGuid,
    pub has_native_import_text_item: bool,
}

impl FRigVMTypeObject {
    /// Construct a native UScriptStruct descriptor such as FVector or FTransform.
    pub fn script_struct(package_name: &str, name: &str, cpp_name: &str) -> Self {
        Self {
            kind: ERigVMTypeObjectKind::ScriptStruct,
            name: name.to_string(),
            package_name: package_name.to_string(),
            path_name: format!("{package_name}.{name}"),
            cpp_prefix: "F".to_string(),
            cpp_type: cpp_name.to_string(),
            custom_guid: FRigVMGuid::default(),
            has_native_import_text_item: false,
        }
    }

    /// Construct a UUserDefinedStruct descriptor with a custom GUID.
    pub fn user_defined_struct(package_name: &str, name: &str, guid: FRigVMGuid) -> Self {
        Self {
            kind: ERigVMTypeObjectKind::UserDefinedStruct,
            name: name.to_string(),
            package_name: package_name.to_string(),
            path_name: format!("{package_name}.{name}"),
            cpp_prefix: "F".to_string(),
            cpp_type: get_unique_struct_type_name_from_guid(guid),
            custom_guid: guid,
            has_native_import_text_item: false,
        }
    }

    /// Construct a UEnum descriptor (native when cpp_type is non-empty, user-defined otherwise).
    pub fn enum_type(package_name: &str, name: &str, cpp_type: &str) -> Self {
        Self {
            kind: ERigVMTypeObjectKind::Enum,
            name: name.to_string(),
            package_name: package_name.to_string(),
            path_name: format!("{package_name}.{name}"),
            cpp_prefix: "E".to_string(),
            cpp_type: cpp_type.to_string(),
            custom_guid: FRigVMGuid::default(),
            has_native_import_text_item: false,
        }
    }

    /// Construct a UClass descriptor.
    pub fn class_type(package_name: &str, name: &str, cpp_prefix: &str) -> Self {
        Self {
            kind: ERigVMTypeObjectKind::Class,
            name: name.to_string(),
            package_name: package_name.to_string(),
            path_name: format!("{package_name}.{name}"),
            cpp_prefix: cpp_prefix.to_string(),
            cpp_type: format!("{cpp_prefix}{name}"),
            custom_guid: FRigVMGuid::default(),
            has_native_import_text_item: false,
        }
    }

    /// Construct a UInterface class descriptor.
    pub fn interface_type(package_name: &str, name: &str) -> Self {
        Self {
            kind: ERigVMTypeObjectKind::Interface,
            name: name.to_string(),
            package_name: package_name.to_string(),
            path_name: format!("{package_name}.{name}"),
            cpp_prefix: "U".to_string(),
            cpp_type: format!("I{name}"),
            custom_guid: FRigVMGuid::default(),
            has_native_import_text_item: false,
        }
    }
}

/// Cached built-in RigVM type indices matching RigVMTypeUtils::TypeIndex.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMTypeIndexConstants {
    pub execute: TRigVMTypeIndex,
    pub execute_array: TRigVMTypeIndex,
    pub bool_type: TRigVMTypeIndex,
    pub float_type: TRigVMTypeIndex,
    pub double_type: TRigVMTypeIndex,
    pub int32_type: TRigVMTypeIndex,
    pub uint32_type: TRigVMTypeIndex,
    pub uint8_type: TRigVMTypeIndex,
    pub fname_type: TRigVMTypeIndex,
    pub fstring_type: TRigVMTypeIndex,
    pub wild_card: TRigVMTypeIndex,
    pub bool_array: TRigVMTypeIndex,
    pub float_array: TRigVMTypeIndex,
    pub double_array: TRigVMTypeIndex,
    pub int32_array: TRigVMTypeIndex,
    pub uint32_array: TRigVMTypeIndex,
    pub uint8_array: TRigVMTypeIndex,
    pub fname_array: TRigVMTypeIndex,
    pub fstring_array: TRigVMTypeIndex,
    pub wild_card_array: TRigVMTypeIndex,
}

impl Default for FRigVMTypeIndexConstants {
    /// Initialize all built-in type indices to RIG_VM_TYPE_INDEX_NONE.
    fn default() -> Self {
        Self {
            execute: RIG_VM_TYPE_INDEX_NONE,
            execute_array: RIG_VM_TYPE_INDEX_NONE,
            bool_type: RIG_VM_TYPE_INDEX_NONE,
            float_type: RIG_VM_TYPE_INDEX_NONE,
            double_type: RIG_VM_TYPE_INDEX_NONE,
            int32_type: RIG_VM_TYPE_INDEX_NONE,
            uint32_type: RIG_VM_TYPE_INDEX_NONE,
            uint8_type: RIG_VM_TYPE_INDEX_NONE,
            fname_type: RIG_VM_TYPE_INDEX_NONE,
            fstring_type: RIG_VM_TYPE_INDEX_NONE,
            wild_card: RIG_VM_TYPE_INDEX_NONE,
            bool_array: RIG_VM_TYPE_INDEX_NONE,
            float_array: RIG_VM_TYPE_INDEX_NONE,
            double_array: RIG_VM_TYPE_INDEX_NONE,
            int32_array: RIG_VM_TYPE_INDEX_NONE,
            uint32_array: RIG_VM_TYPE_INDEX_NONE,
            uint8_array: RIG_VM_TYPE_INDEX_NONE,
            fname_array: RIG_VM_TYPE_INDEX_NONE,
            fstring_array: RIG_VM_TYPE_INDEX_NONE,
            wild_card_array: RIG_VM_TYPE_INDEX_NONE,
        }
    }
}

/// Resolver map for user-defined struct and enum type names matching FRigVMUserDefinedTypeResolver.
#[derive(Debug, Default, Clone)]
pub struct FRigVMUserDefinedTypeResolver {
    object_map: BTreeMap<String, FRigVMTypeObject>,
}

impl FRigVMUserDefinedTypeResolver {
    /// Create an empty user-defined type resolver.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a user-defined type name mapping.
    pub fn register(&mut self, type_name: impl Into<String>, object: FRigVMTypeObject) {
        self.object_map.insert(type_name.into(), object);
    }

    /// Look up a type object by C++ type name.
    pub fn get_type_object_by_name(&self, type_name: &str) -> Option<&FRigVMTypeObject> {
        self.object_map.get(type_name)
    }

    /// Return true when at least one mapping is registered.
    pub fn is_valid(&self) -> bool {
        !self.object_map.is_empty()
    }
}

/// Plugin module prefix reference count entry.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct FRigVMPluginReferences {
    plugin_name: String,
    count: u16,
}

/// Cache mapping package/script prefixes to owning plugin names matching FRigVMPluginsPrefixCache.
#[derive(Debug, Default, Clone)]
pub struct FRigVMPluginsPrefixCache {
    cached_plugin_prefixes: BTreeMap<String, FRigVMPluginReferences>,
    initialized: bool,
}

impl FRigVMPluginsPrefixCache {
    /// Create a new empty plugin prefix cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register all script and content prefixes for a mounted plugin.
    pub fn mount_plugin(&mut self, plugin_name: &str, module_names: &[&str]) {
        for prefix in get_plugin_module_prefixes(plugin_name, module_names) {
            let entry = self.cached_plugin_prefixes.entry(prefix).or_default();
            entry.plugin_name = plugin_name.to_string();
            entry.count = entry.count.saturating_add(1);
        }
        self.initialized = true;
    }

    /// Unregister prefixes for an unmounted plugin when its reference count hits zero.
    pub fn unmount_plugin(&mut self, plugin_name: &str, module_names: &[&str]) {
        for prefix in get_plugin_module_prefixes(plugin_name, module_names) {
            if let Some(entry) = self.cached_plugin_prefixes.get_mut(&prefix) {
                entry.count = entry.count.saturating_sub(1);
                if entry.count == 0 {
                    self.cached_plugin_prefixes.remove(&prefix);
                }
            }
        }
    }

    /// Resolve the owning plugin name for an object path matching UE 6 GetPluginName.
    pub fn get_plugin_name(&self, object_path: &str) -> String {
        if object_path.is_empty() {
            return String::new();
        }
        if object_path.starts_with("/Script/") {
            if let Some(period_pos) = object_path.find('.')
                && let Some(entry) = self.cached_plugin_prefixes.get(&object_path[..=period_pos])
            {
                return entry.plugin_name.clone();
            }
        } else if object_path.len() > 1
            && let Some(rel_slash) = object_path[1..].find('/')
        {
            let second_slash = rel_slash + 1;
            if let Some(entry) = self
                .cached_plugin_prefixes
                .get(&object_path[..=second_slash])
            {
                return entry.plugin_name.clone();
            }
        }
        String::new()
    }
}

/// Return true if the C++ type string represents a TArray<...>.
pub fn is_array_type(cpp_type: &str) -> bool {
    cpp_type.starts_with(TARRAY_PREFIX)
}

/// Wrap a base C++ type string into TArray<BaseType>.
pub fn array_type_from_base_type(cpp_type: &str) -> String {
    join_two("", cpp_type, TARRAY_PREFIX, None, Some(">"))
}

/// Strip one outer TArray<...> wrapper from an array C++ type string.
pub fn base_type_from_array_type(cpp_type: &str) -> String {
    if cpp_type.starts_with(TARRAY_PREFIX) && cpp_type.ends_with('>') {
        cpp_type[TARRAY_PREFIX.len()..cpp_type.len() - 1].to_string()
    } else {
        cpp_type.to_string()
    }
}

/// Format a unique user-defined struct C++ type name from its GUID.
pub fn get_unique_struct_type_name_from_guid(guid: FRigVMGuid) -> String {
    format!("FUserDefinedStruct_{}", guid.to_digits())
}

/// Resolve the unique C++ type name for a script or user-defined struct descriptor.
pub fn get_unique_struct_type_name(obj: &FRigVMTypeObject) -> String {
    if obj.kind == ERigVMTypeObjectKind::UserDefinedStruct {
        get_unique_struct_type_name_from_guid(obj.custom_guid)
    } else {
        obj.cpp_type.clone()
    }
}

/// Resolve the C++ type name for a native or user-defined enum descriptor.
pub fn cpp_type_from_enum(obj: &FRigVMTypeObject) -> String {
    if obj.cpp_type.is_empty() {
        format!(
            "EUserDefinedEnum_{}_{:08x}",
            obj.name,
            hash_str_u32(&obj.path_name)
        )
    } else {
        obj.cpp_type.clone()
    }
}

/// Return true if the C++ type string is a TSubclassOf<...> class reference.
pub fn is_uclass_type(cpp_type: &str) -> bool {
    cpp_type.starts_with(TSUBCLASS_OF_PREFIX)
}

/// Return true if the C++ type string is a TObjectPtr<...> object reference.
pub fn is_uobject_type(cpp_type: &str) -> bool {
    cpp_type.starts_with(TOBJECT_PTR_PREFIX)
}

/// Return true if the C++ type string is a TScriptInterface<...> interface reference.
pub fn is_interface_type(cpp_type: &str) -> bool {
    cpp_type.starts_with(TSCRIPT_INTERFACE_PREFIX)
}

/// Return the wildcard C++ type name matching FRigVMUnknownType.
pub fn get_wild_card_cpp_type() -> &'static str {
    FRigVMUnknownType::static_struct_name()
}

/// Return the wildcard array C++ type name.
pub fn get_wild_card_array_cpp_type() -> String {
    array_type_from_base_type(get_wild_card_cpp_type())
}

/// Return true when a C++ type requires an accompanying reflection type object.
pub fn requires_cpp_type_object(cpp_type: &str) -> bool {
    const NOT_REQUIRING: [&str; 8] = [
        "FString", "FName", "float", "uint", "uint8", "uint16", "uint32", "uint64",
    ];
    const PREFIXES: [&str; 6] = [
        "F",
        "E",
        "U",
        "TObjectPtr<",
        "TScriptInterface<",
        "TSubclassOf<",
    ];
    let mut view = cpp_type;
    while view.starts_with(TARRAY_PREFIX) && view.ends_with('>') {
        view = &view[TARRAY_PREFIX.len()..view.len() - 1];
    }
    if NOT_REQUIRING.contains(&view) {
        return false;
    }
    PREFIXES.iter().any(|prefix| view.starts_with(prefix))
}

/// Format the C++ type string corresponding to a reflected type object.
pub fn cpp_type_from_object(obj: &FRigVMTypeObject, class_arg_type: EClassArgType) -> String {
    match obj.kind {
        ERigVMTypeObjectKind::Class => match class_arg_type {
            EClassArgType::AsClass => format!("TSubclassOf<{}{}>", obj.cpp_prefix, obj.name),
            EClassArgType::AsObject => format!("TObjectPtr<{}{}>", obj.cpp_prefix, obj.name),
        },
        ERigVMTypeObjectKind::Interface => match class_arg_type {
            EClassArgType::AsClass => format!("TSubclassOf<{}{}>", obj.cpp_prefix, obj.name),
            EClassArgType::AsObject => format!("TScriptInterface<I{}>", obj.name),
        },
        ERigVMTypeObjectKind::ScriptStruct | ERigVMTypeObjectKind::UserDefinedStruct => {
            get_unique_struct_type_name(obj)
        }
        ERigVMTypeObjectKind::Enum => cpp_type_from_enum(obj),
        ERigVMTypeObjectKind::Object => {
            if supports_uobjects() {
                format!("TObjectPtr<{}{}>", obj.cpp_prefix, obj.name)
            } else {
                String::new()
            }
        }
    }
}

/// Normalize spaces around template angle brackets in a C++ type string.
pub fn cleanup_cpp_type(cpp_type: &mut String) {
    if cpp_type.contains('<') || cpp_type.contains('>') {
        *cpp_type = cpp_type
            .replace("< ", "<")
            .replace(" >", ">")
            .replace(" <", "<")
            .replace("> ", ">");
    }
}

/// Normalize a C++ type string against an optional type object and array nesting depth.
pub fn post_process_cpp_type(cpp_type: &str, type_object: Option<&FRigVMTypeObject>) -> String {
    let mut cleaned = cpp_type.to_string();
    cleanup_cpp_type(&mut cleaned);
    if let Some(obj) = type_object {
        let is_class = cleaned.starts_with(TSUBCLASS_OF_PREFIX);
        let mut resolved = cpp_type_from_object(
            obj,
            if is_class {
                EClassArgType::AsClass
            } else {
                EClassArgType::AsObject
            },
        );
        if resolved != cleaned {
            let mut template_type = cleaned;
            while is_array_type(&template_type) {
                resolved = array_type_from_base_type(&resolved);
                template_type = base_type_from_array_type(&template_type);
            }
        }
        return resolved;
    }
    cleaned
}

/// Return true if a native struct's ImportTextItem is audited inert (no object lookup).
pub fn is_inert_native_text_importer(package_name: &str, struct_name: &str) -> bool {
    const INERT: [(&str, &str); 6] = [
        ("/Script/CoreUObject", "Guid"),
        ("/Script/CoreUObject", "DateTime"),
        ("/Script/CoreUObject", "Timespan"),
        ("/Script/InputCore", "Key"),
        ("/Script/GameplayTags", "GameplayTag"),
        ("/Script/GameplayTags", "GameplayTagContainer"),
    ];
    INERT
        .iter()
        .any(|(pkg, name)| *pkg == package_name && *name == struct_name)
}

/// Classify whether importing text into a C++ type could resolve an object or asset reference.
pub fn can_text_import_resolve_reference(
    cpp_type: &str,
    type_object: Option<&FRigVMTypeObject>,
) -> bool {
    if let Some(obj) = type_object {
        return match obj.kind {
            ERigVMTypeObjectKind::Enum => false,
            ERigVMTypeObjectKind::Class
            | ERigVMTypeObjectKind::Interface
            | ERigVMTypeObjectKind::Object => true,
            ERigVMTypeObjectKind::ScriptStruct | ERigVMTypeObjectKind::UserDefinedStruct => {
                if obj.has_native_import_text_item {
                    !is_inert_native_text_importer(&obj.package_name, &obj.name)
                } else {
                    false
                }
            }
        };
    }
    let mut base = cpp_type.to_string();
    while is_array_type(&base) {
        base = base_type_from_array_type(&base);
    }
    const SAFE_VALUES: [&str; 14] = [
        BOOL_TYPE,
        FLOAT_TYPE,
        DOUBLE_TYPE,
        "int8",
        "int16",
        INT_TYPE,
        INT32_TYPE,
        INT64_TYPE,
        UINT8_TYPE,
        "uint16",
        UINT32_TYPE,
        UINT64_TYPE,
        FNAME_TYPE,
        FSTRING_TYPE,
    ];
    !SAFE_VALUES.contains(&base.as_str())
}

/// Return the `/Script/<Module>.` and `/<Plugin>/` path prefixes owned by a plugin.
pub fn get_plugin_module_prefixes(plugin_name: &str, module_names: &[&str]) -> Vec<String> {
    let mut prefixes = Vec::with_capacity(module_names.len() + 1);
    for module in module_names {
        prefixes.push(format!("/Script/{module}."));
    }
    let plugin_prefix = format!("/{plugin_name}/");
    if !prefixes.contains(&plugin_prefix) {
        prefixes.push(plugin_prefix);
    }
    prefixes
}
