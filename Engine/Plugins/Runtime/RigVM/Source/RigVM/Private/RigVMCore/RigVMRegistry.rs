use crate::rig_vm_function::{FRigVMFunction, FRigVMFunctionArgument};
use crate::rig_vm_template::{
    ERigVMTemplateTypeCategory, FRigVMTemplate, FRigVMTemplateArgumentInfo,
    FRigVMTemplateArgumentType,
};
use crate::rig_vm_type_utils as type_utils;
use crate::rig_vm_variant::{hash_combine_u32, hash_str_u32};
use std::collections::{BTreeMap, HashSet};
use std::sync::RwLock;

/// Class registration mode matching UE 6 FRigVMRegistry_NoLock::ERegisterObjectOperation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ERegisterObjectOperation {
    Class,
    ClassAndParents,
    ClassAndChildren,
    ClassAndChildrenIncludingNonNative,
}

/// Internal type slot stored in FRigVMRegistryNoLock matching FTypeInfo.
#[derive(Debug, Clone)]
pub struct FRigVMTypeInfo {
    pub arg_type: FRigVMTemplateArgumentType,
    pub base_type_index: type_utils::TRigVMTypeIndex,
    pub array_type_index: type_utils::TRigVMTypeIndex,
    pub is_array: bool,
    pub is_execute: bool,
    pub hash: u32,
}

impl Default for FRigVMTypeInfo {
    /// Construct an unknown placeholder type info slot.
    fn default() -> Self {
        Self {
            arg_type: FRigVMTemplateArgumentType::wildcard(),
            base_type_index: type_utils::RIG_VM_TYPE_INDEX_NONE,
            array_type_index: type_utils::RIG_VM_TYPE_INDEX_NONE,
            is_array: false,
            is_execute: false,
            hash: u32::MAX,
        }
    }
}

/// Unlocked RigVM type, function, and template registry matching UE 6 FRigVMRegistry_NoLock.
#[derive(Debug, Clone)]
pub struct FRigVMRegistryNoLock {
    is_global_registry: bool,
    type_indices: type_utils::FRigVMTypeIndexConstants,
    types: Vec<FRigVMTypeInfo>,
    type_to_index: BTreeMap<String, type_utils::TRigVMTypeIndex>,
    types_per_category: BTreeMap<ERigVMTemplateTypeCategory, Vec<type_utils::TRigVMTypeIndex>>,
    templates_per_category: BTreeMap<ERigVMTemplateTypeCategory, Vec<usize>>,
    functions: Vec<FRigVMFunction>,
    function_name_to_index: BTreeMap<String, usize>,
    templates: Vec<FRigVMTemplate>,
    template_notation_to_index: BTreeMap<String, usize>,
    nativized_callable_hash_to_function_index: BTreeMap<u32, usize>,
    allowed_structs: HashSet<String>,
    allowed_classes: HashSet<String>,
}

impl FRigVMRegistryNoLock {
    /// Return the 10 UE 6 base math struct C++ names registered during initialization.
    pub fn get_math_type_names() -> &'static [&'static str] {
        &[
            "FRotator",
            "FQuat",
            "FTransform",
            "FLinearColor",
            "FColor",
            "FPlane",
            "FVector",
            "FVector2D",
            "FVector4",
            "FBox2D",
        ]
    }

    /// Create a global RigVM registry initialized with all UE 6 built-in and math types.
    pub fn new_global() -> Self {
        let mut reg = Self::empty(true);
        reg.initialize_base_types();
        reg
    }

    /// Create a localized independent RigVM registry initialized with the 20 core base types.
    pub fn create_localized_registry() -> Self {
        let mut reg = Self::empty(false);
        reg.initialize_base_types();
        reg
    }

    /// Clone an existing registry into an independent localized registry.
    pub fn clone_localized_registry(&self) -> Self {
        let mut cloned = self.clone();
        cloned.is_global_registry = false;
        cloned
    }

    /// Construct an uninitialized registry shell.
    fn empty(is_global_registry: bool) -> Self {
        Self {
            is_global_registry,
            type_indices: type_utils::FRigVMTypeIndexConstants::default(),
            types: Vec::new(),
            type_to_index: BTreeMap::new(),
            types_per_category: BTreeMap::new(),
            templates_per_category: BTreeMap::new(),
            functions: Vec::new(),
            function_name_to_index: BTreeMap::new(),
            templates: Vec::new(),
            template_notation_to_index: BTreeMap::new(),
            nativized_callable_hash_to_function_index: BTreeMap::new(),
            allowed_structs: HashSet::new(),
            allowed_classes: HashSet::new(),
        }
    }

    /// Return true for the singleton global registry.
    pub fn is_global_registry(&self) -> bool {
        self.is_global_registry
    }

    /// Return cached built-in type indices matching RigVMTypeUtils::TypeIndex.
    pub fn type_index(&self) -> &type_utils::FRigVMTypeIndexConstants {
        &self.type_indices
    }

    /// Initialize category tables and register the 20 deterministic core types in UE 6 order.
    fn initialize_base_types(&mut self) {
        let all_categories = [
            ERigVMTemplateTypeCategory::Execute,
            ERigVMTemplateTypeCategory::SingleAnyValue,
            ERigVMTemplateTypeCategory::ArrayAnyValue,
            ERigVMTemplateTypeCategory::ArrayArrayAnyValue,
            ERigVMTemplateTypeCategory::SingleSimpleValue,
            ERigVMTemplateTypeCategory::ArraySimpleValue,
            ERigVMTemplateTypeCategory::ArrayArraySimpleValue,
            ERigVMTemplateTypeCategory::SingleMathStructValue,
            ERigVMTemplateTypeCategory::ArrayMathStructValue,
            ERigVMTemplateTypeCategory::ArrayArrayMathStructValue,
            ERigVMTemplateTypeCategory::SingleScriptStructValue,
            ERigVMTemplateTypeCategory::ArrayScriptStructValue,
            ERigVMTemplateTypeCategory::ArrayArrayScriptStructValue,
            ERigVMTemplateTypeCategory::SingleEnumValue,
            ERigVMTemplateTypeCategory::ArrayEnumValue,
            ERigVMTemplateTypeCategory::ArrayArrayEnumValue,
            ERigVMTemplateTypeCategory::SingleObjectValue,
            ERigVMTemplateTypeCategory::ArrayObjectValue,
            ERigVMTemplateTypeCategory::ArrayArrayObjectValue,
        ];
        for cat in all_categories {
            self.types_per_category.entry(cat).or_default();
            self.templates_per_category.entry(cat).or_default();
        }

        let exec_obj = type_utils::FRigVMTypeObject::script_struct(
            "/Script/RigVM",
            "RigVMExecuteContext",
            "FRigVMExecuteContext",
        );
        self.type_indices.execute = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            "FRigVMExecuteContext",
            Some(exec_obj.clone()),
        ));
        self.type_indices.execute_array = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            "TArray<FRigVMExecuteContext>",
            Some(exec_obj),
        ));
        self.type_indices.bool_type =
            self.find_or_add_type(FRigVMTemplateArgumentType::new(type_utils::BOOL_TYPE, None));
        self.type_indices.float_type = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            type_utils::FLOAT_TYPE,
            None,
        ));
        self.type_indices.double_type = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            type_utils::DOUBLE_TYPE,
            None,
        ));
        self.type_indices.int32_type = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            type_utils::INT32_TYPE,
            None,
        ));
        self.type_indices.uint32_type = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            type_utils::UINT32_TYPE,
            None,
        ));
        self.type_indices.uint8_type = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            type_utils::UINT8_TYPE,
            None,
        ));
        self.type_indices.fname_type = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            type_utils::FNAME_TYPE,
            None,
        ));
        self.type_indices.fstring_type = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            type_utils::FSTRING_TYPE,
            None,
        ));
        self.type_indices.wild_card = self.find_or_add_type(FRigVMTemplateArgumentType::wildcard());
        self.type_indices.bool_array = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            type_utils::BOOL_ARRAY_TYPE,
            None,
        ));
        self.type_indices.float_array = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            type_utils::FLOAT_ARRAY_TYPE,
            None,
        ));
        self.type_indices.double_array = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            type_utils::DOUBLE_ARRAY_TYPE,
            None,
        ));
        self.type_indices.int32_array = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            type_utils::INT32_ARRAY_TYPE,
            None,
        ));
        self.type_indices.uint32_array = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            type_utils::UINT32_ARRAY_TYPE,
            None,
        ));
        self.type_indices.uint8_array = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            type_utils::UINT8_ARRAY_TYPE,
            None,
        ));
        self.type_indices.fname_array = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            type_utils::FNAME_ARRAY_TYPE,
            None,
        ));
        self.type_indices.fstring_array = self.find_or_add_type(FRigVMTemplateArgumentType::new(
            type_utils::FSTRING_ARRAY_TYPE,
            None,
        ));
        self.type_indices.wild_card_array =
            self.find_or_add_type(FRigVMTemplateArgumentType::wildcard_array());

        if self.is_global_registry {
            for &math_name in Self::get_math_type_names() {
                let short = math_name.strip_prefix('F').unwrap_or(math_name);
                let obj = type_utils::FRigVMTypeObject::script_struct(
                    "/Script/CoreUObject",
                    short,
                    math_name,
                );
                self.find_or_add_type(FRigVMTemplateArgumentType::new(math_name, Some(obj)));
            }
        }
    }

    /// Register a type (along with its 1D and 2D array siblings) and return its type index.
    pub fn find_or_add_type(
        &mut self,
        arg_type: FRigVMTemplateArgumentType,
    ) -> type_utils::TRigVMTypeIndex {
        if !arg_type.is_valid() {
            return type_utils::RIG_VM_TYPE_INDEX_NONE;
        }
        if let Some(&existing) = self.type_to_index.get(&arg_type.cpp_type) {
            return existing;
        }
        let mut base_cpp = arg_type.cpp_type.clone();
        while type_utils::is_array_type(&base_cpp) {
            base_cpp = type_utils::base_type_from_array_type(&base_cpp);
        }
        let is_exec = base_cpp == "FRigVMExecuteContext" || base_cpp == "FRigVMExecutePin";
        let is_wildcard = base_cpp == type_utils::get_wild_card_cpp_type();
        let is_math = Self::get_math_type_names().contains(&base_cpp.as_str());

        let mut prev_idx = type_utils::RIG_VM_TYPE_INDEX_NONE;
        let mut current_cpp = base_cpp.clone();
        for dim in 0..3usize {
            let resolved_idx = if let Some(&existing) = self.type_to_index.get(&current_cpp) {
                existing
            } else {
                let idx = self.types.len() as type_utils::TRigVMTypeIndex;
                let info = FRigVMTypeInfo {
                    arg_type: FRigVMTemplateArgumentType {
                        cpp_type: current_cpp.clone(),
                        cpp_type_object: arg_type.cpp_type_object.clone(),
                    },
                    base_type_index: if dim == 0 {
                        type_utils::RIG_VM_TYPE_INDEX_NONE
                    } else {
                        prev_idx
                    },
                    array_type_index: type_utils::RIG_VM_TYPE_INDEX_NONE,
                    is_array: dim > 0,
                    is_execute: is_exec && dim == 0,
                    hash: u32::MAX,
                };
                self.types.push(info);
                self.type_to_index.insert(current_cpp.clone(), idx);
                if dim > 0
                    && let Ok(prev) = usize::try_from(prev_idx)
                {
                    self.types[prev].array_type_index = idx;
                }
                if !is_wildcard {
                    self.register_type_categories(
                        dim,
                        idx,
                        is_exec,
                        is_math,
                        arg_type.cpp_type_object.as_ref(),
                    );
                }
                idx
            };
            prev_idx = resolved_idx;
            current_cpp = type_utils::array_type_from_base_type(&current_cpp);
        }
        self.get_type_index_from_cpp_type(&arg_type.cpp_type)
    }

    /// Assign a newly registered type slot to its UE 6 type categories.
    fn register_type_categories(
        &mut self,
        dim: usize,
        idx: type_utils::TRigVMTypeIndex,
        is_exec: bool,
        is_math: bool,
        obj: Option<&type_utils::FRigVMTypeObject>,
    ) {
        if is_exec {
            if dim == 0 {
                self.push_category(ERigVMTemplateTypeCategory::Execute, idx);
            }
            return;
        }
        let any_cat = match dim {
            0 => ERigVMTemplateTypeCategory::SingleAnyValue,
            1 => ERigVMTemplateTypeCategory::ArrayAnyValue,
            _ => ERigVMTemplateTypeCategory::ArrayArrayAnyValue,
        };
        self.push_category(any_cat, idx);

        match obj.map(|o| o.kind) {
            None => {
                let simple = match dim {
                    0 => ERigVMTemplateTypeCategory::SingleSimpleValue,
                    1 => ERigVMTemplateTypeCategory::ArraySimpleValue,
                    _ => ERigVMTemplateTypeCategory::ArrayArraySimpleValue,
                };
                self.push_category(simple, idx);
            }
            Some(
                type_utils::ERigVMTypeObjectKind::ScriptStruct
                | type_utils::ERigVMTypeObjectKind::UserDefinedStruct,
            ) => {
                if is_math {
                    let math = match dim {
                        0 => ERigVMTemplateTypeCategory::SingleMathStructValue,
                        1 => ERigVMTemplateTypeCategory::ArrayMathStructValue,
                        _ => ERigVMTemplateTypeCategory::ArrayArrayMathStructValue,
                    };
                    self.push_category(math, idx);
                }
                let st = match dim {
                    0 => ERigVMTemplateTypeCategory::SingleScriptStructValue,
                    1 => ERigVMTemplateTypeCategory::ArrayScriptStructValue,
                    _ => ERigVMTemplateTypeCategory::ArrayArrayScriptStructValue,
                };
                self.push_category(st, idx);
            }
            Some(type_utils::ERigVMTypeObjectKind::Enum) => {
                let en = match dim {
                    0 => ERigVMTemplateTypeCategory::SingleEnumValue,
                    1 => ERigVMTemplateTypeCategory::ArrayEnumValue,
                    _ => ERigVMTemplateTypeCategory::ArrayArrayEnumValue,
                };
                self.push_category(en, idx);
            }
            Some(
                type_utils::ERigVMTypeObjectKind::Class
                | type_utils::ERigVMTypeObjectKind::Interface
                | type_utils::ERigVMTypeObjectKind::Object,
            ) => {
                let ob = match dim {
                    0 => ERigVMTemplateTypeCategory::SingleObjectValue,
                    1 => ERigVMTemplateTypeCategory::ArrayObjectValue,
                    _ => ERigVMTemplateTypeCategory::ArrayArrayObjectValue,
                };
                self.push_category(ob, idx);
            }
        }
    }

    /// Append a type index to a category list without duplicates.
    fn push_category(
        &mut self,
        category: ERigVMTemplateTypeCategory,
        idx: type_utils::TRigVMTypeIndex,
    ) {
        let list = self.types_per_category.entry(category).or_default();
        if !list.contains(&idx) {
            list.push(idx);
        }
    }

    /// Remove a base type and its 1D/2D array siblings, notifying dependent templates.
    pub fn remove_type(&mut self, base_type_index: type_utils::TRigVMTypeIndex) -> bool {
        let Ok(idx0) = usize::try_from(base_type_index) else {
            return false;
        };
        let Some(info0) = self.types.get(idx0) else {
            return false;
        };
        if info0.arg_type.is_unknown_type() || info0.is_array {
            return false;
        }
        let idx1 = info0.array_type_index;
        let idx2 = usize::try_from(idx1)
            .ok()
            .and_then(|i| self.types.get(i))
            .map_or(type_utils::RIG_VM_TYPE_INDEX_NONE, |t| t.array_type_index);
        for type_idx in [base_type_index, idx1, idx2] {
            if let Ok(slot) = usize::try_from(type_idx)
                && let Some(info) = self.types.get_mut(slot)
            {
                self.type_to_index.remove(&info.arg_type.cpp_type);
                *info = FRigVMTypeInfo::default();
                let snapshot = self.clone();
                for template in &mut self.templates {
                    template.handle_type_removal(type_idx, &snapshot);
                }
            }
        }
        true
    }

    /// Return the total number of type slots currently allocated.
    pub fn num_types(&self) -> usize {
        self.types.len()
    }

    /// Look up a type descriptor by index.
    pub fn get_type(
        &self,
        type_index: type_utils::TRigVMTypeIndex,
    ) -> Option<&FRigVMTemplateArgumentType> {
        usize::try_from(type_index)
            .ok()
            .and_then(|i| self.types.get(i))
            .map(|info| &info.arg_type)
    }

    /// Look up a type index from its canonical C++ type name.
    pub fn get_type_index_from_cpp_type(&self, cpp_type: &str) -> type_utils::TRigVMTypeIndex {
        self.type_to_index
            .get(cpp_type)
            .copied()
            .unwrap_or(type_utils::RIG_VM_TYPE_INDEX_NONE)
    }

    /// Return true when a type index refers to an array type.
    pub fn is_array_type(&self, type_index: type_utils::TRigVMTypeIndex) -> bool {
        usize::try_from(type_index)
            .ok()
            .and_then(|i| self.types.get(i))
            .is_some_and(|info| info.is_array)
    }

    /// Return true when a type index refers to an execute context type.
    pub fn is_execute_type(&self, type_index: type_utils::TRigVMTypeIndex) -> bool {
        usize::try_from(type_index)
            .ok()
            .and_then(|i| self.types.get(i))
            .is_some_and(|info| info.is_execute)
    }

    /// Return true when a type index refers to the scalar or array wildcard type.
    pub fn is_wild_card_type(&self, type_index: type_utils::TRigVMTypeIndex) -> bool {
        type_index == self.type_indices.wild_card || type_index == self.type_indices.wild_card_array
    }

    /// Count nested array dimensions for a registered type index.
    pub fn get_array_dimensions_for_type(
        &self,
        mut type_index: type_utils::TRigVMTypeIndex,
    ) -> i32 {
        let mut dims = 0;
        while let Ok(i) = usize::try_from(type_index)
            && let Some(info) = self.types.get(i)
            && info.is_array
        {
            dims += 1;
            type_index = info.base_type_index;
        }
        dims
    }

    /// Return the 1D array type index for a base type index.
    pub fn get_array_type_from_base_type_index(
        &self,
        type_index: type_utils::TRigVMTypeIndex,
    ) -> type_utils::TRigVMTypeIndex {
        usize::try_from(type_index)
            .ok()
            .and_then(|i| self.types.get(i))
            .map_or(type_utils::RIG_VM_TYPE_INDEX_NONE, |info| {
                info.array_type_index
            })
    }

    /// Return the element type index for an array type index.
    pub fn get_base_type_from_array_type_index(
        &self,
        type_index: type_utils::TRigVMTypeIndex,
    ) -> type_utils::TRigVMTypeIndex {
        usize::try_from(type_index)
            .ok()
            .and_then(|i| self.types.get(i))
            .map_or(type_utils::RIG_VM_TYPE_INDEX_NONE, |info| {
                info.base_type_index
            })
    }

    /// Return all registered type indices belonging to a category.
    pub fn get_types_for_category(
        &self,
        category: ERigVMTemplateTypeCategory,
    ) -> &[type_utils::TRigVMTypeIndex] {
        self.types_per_category
            .get(&category)
            .map_or(&[], Vec::as_slice)
    }

    /// Return true when two type indices match, optionally permitting float/double casts.
    pub fn can_match_types(
        &self,
        a: type_utils::TRigVMTypeIndex,
        b: type_utils::TRigVMTypeIndex,
        allow_floating_point_casts: bool,
    ) -> bool {
        if a == b {
            return true;
        }
        if a == type_utils::RIG_VM_TYPE_INDEX_NONE || b == type_utils::RIG_VM_TYPE_INDEX_NONE {
            return false;
        }
        if self.is_wild_card_type(a) || self.is_wild_card_type(b) {
            return self.is_array_type(a) == self.is_array_type(b);
        }
        if allow_floating_point_casts {
            let pair = (a, b);
            let ti = &self.type_indices;
            if pair == (ti.float_type, ti.double_type)
                || pair == (ti.double_type, ti.float_type)
                || pair == (ti.float_array, ti.double_array)
                || pair == (ti.double_array, ti.float_array)
            {
                return true;
            }
        }
        false
    }

    /// Compute a stable 32-bit hash for a registered type index.
    pub fn get_hash_for_type(&self, type_index: type_utils::TRigVMTypeIndex) -> u32 {
        let Ok(i) = usize::try_from(type_index) else {
            return u32::MAX;
        };
        let Some(info) = self.types.get(i) else {
            return u32::MAX;
        };
        if info.hash != u32::MAX {
            return info.hash;
        }
        hash_str_u32(&info.arg_type.cpp_type)
    }

    /// Register a struct-backed RigVM function and return its stable function index.
    pub fn register_function(
        &mut self,
        name: &str,
        struct_name: &str,
        arguments: Vec<FRigVMFunctionArgument>,
    ) -> usize {
        if let Some(&existing) = self.function_name_to_index.get(name) {
            return existing;
        }
        let idx = self.functions.len();
        let func = FRigVMFunction::new(name, struct_name, idx as i32, arguments);
        self.functions.push(func);
        self.function_name_to_index.insert(name.to_string(), idx);
        idx
    }

    /// Invalidate a registered function slot while preserving indices of all other functions.
    pub fn remove_function(&mut self, function_index: usize) -> bool {
        let Some(func) = self.functions.get_mut(function_index) else {
            return false;
        };
        if !func.is_valid() {
            return false;
        }
        self.function_name_to_index.remove(&func.name);
        *func = FRigVMFunction::default();
        true
    }

    /// Find a registered function by exact full name.
    pub fn find_function(&self, name: &str) -> Option<&FRigVMFunction> {
        let &idx = self.function_name_to_index.get(name)?;
        self.functions.get(idx).filter(|f| f.is_valid())
    }

    /// Return all registered function slots.
    pub fn functions(&self) -> &[FRigVMFunction] {
        &self.functions
    }

    /// Find or create a template from argument infos and return its template index.
    pub fn get_or_add_template_from_arguments(
        &mut self,
        name: &str,
        infos: &[FRigVMTemplateArgumentInfo],
        uses_dispatch: bool,
    ) -> usize {
        let notation = FRigVMTemplate::compute_notation_from_infos(name, infos);
        if let Some(&existing) = self.template_notation_to_index.get(&notation) {
            return existing;
        }
        let mut template = FRigVMTemplate::from_infos(name, infos, uses_dispatch, self);
        let idx = self.templates.len();
        template.index = idx as i32;
        for arg in &template.arguments {
            for &cat in &arg.type_categories {
                self.templates_per_category
                    .entry(cat)
                    .or_default()
                    .push(idx);
            }
        }
        self.template_notation_to_index.insert(notation, idx);
        self.templates.push(template);
        idx
    }

    /// Find a template by its notation string.
    pub fn find_template(&self, notation: &str) -> Option<&FRigVMTemplate> {
        let &idx = self.template_notation_to_index.get(notation)?;
        self.templates.get(idx).filter(|t| t.is_valid())
    }

    /// Remove a template slot while preserving indices of remaining templates.
    pub fn remove_template(&mut self, template_index: usize) -> bool {
        let Some(template) = self.templates.get_mut(template_index) else {
            return false;
        };
        if !template.is_valid() {
            return false;
        }
        self.template_notation_to_index.remove(&template.notation);
        *template = FRigVMTemplate::default();
        true
    }

    /// Register a nativized callable hash mapping without overwriting conflicts.
    pub fn register_nativized_callable(
        &mut self,
        callable_hash: u32,
        function_index: usize,
    ) -> bool {
        if let Some(&existing) = self
            .nativized_callable_hash_to_function_index
            .get(&callable_hash)
        {
            return existing == function_index;
        }
        self.nativized_callable_hash_to_function_index
            .insert(callable_hash, function_index);
        true
    }

    /// Look up a registered nativized function by callable hash.
    pub fn find_function_by_callable_hash(&self, callable_hash: u32) -> Option<&FRigVMFunction> {
        let &idx = self
            .nativized_callable_hash_to_function_index
            .get(&callable_hash)?;
        self.functions.get(idx).filter(|f| f.is_valid())
    }

    /// Compute the nativized callable lookup key matching UE 6 GetNativizedCallableKey.
    pub fn get_nativized_callable_key(function_header_name: &str, function_hash: u32) -> u32 {
        hash_combine_u32(hash_str_u32(function_header_name), function_hash)
    }

    /// Allow a struct C++ name to be registered as a RigVM type.
    pub fn register_allowed_struct(&mut self, struct_name: impl Into<String>) {
        self.allowed_structs.insert(struct_name.into());
    }

    /// Allow a class C++ name to be registered as a RigVM object/class type.
    pub fn register_allowed_class(
        &mut self,
        class_name: impl Into<String>,
        _operation: ERegisterObjectOperation,
    ) {
        self.allowed_classes.insert(class_name.into());
    }
}

/// Thread-safe RwLock-guarded RigVM registry matching UE 6 FRigVMRegistry_RWLock.
pub struct FRigVMRegistry {
    inner: RwLock<FRigVMRegistryNoLock>,
}

impl Default for FRigVMRegistry {
    /// Construct a locked global-layout RigVM registry.
    fn default() -> Self {
        Self::new_global()
    }
}

impl FRigVMRegistry {
    /// Create a locked global RigVM registry.
    pub fn new_global() -> Self {
        Self {
            inner: RwLock::new(FRigVMRegistryNoLock::new_global()),
        }
    }

    /// Execute a read closure against the guarded registry.
    pub fn read<R>(&self, f: impl FnOnce(&FRigVMRegistryNoLock) -> R) -> Result<R, String> {
        let guard = self
            .inner
            .read()
            .map_err(|_| "RigVM registry read lock poisoned".to_string())?;
        Ok(f(&guard))
    }

    /// Execute a write closure against the guarded registry.
    pub fn write<R>(&self, f: impl FnOnce(&mut FRigVMRegistryNoLock) -> R) -> Result<R, String> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| "RigVM registry write lock poisoned".to_string())?;
        Ok(f(&mut guard))
    }
}
