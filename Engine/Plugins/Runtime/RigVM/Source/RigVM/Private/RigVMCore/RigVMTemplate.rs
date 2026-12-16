use crate::rig_vm_function::{ERigVMPinDirection, FRigVMExecuteArgument};
use crate::rig_vm_registry::FRigVMRegistryNoLock;
use crate::rig_vm_string_utils::{join_strings, make_template_notation, split_string};
use crate::rig_vm_type_utils as type_utils;
use crate::rig_vm_variant::{hash_combine_u32, hash_str_u32};
use std::collections::BTreeMap;

/// Map from template argument name to registered RigVM type index.
pub type FRigVMTemplateTypeMap = BTreeMap<String, type_utils::TRigVMTypeIndex>;

/// Argument type pair matching UE 6 FRigVMTemplateArgumentType.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FRigVMTemplateArgumentType {
    pub cpp_type: String,
    pub cpp_type_object: Option<type_utils::FRigVMTypeObject>,
}

impl Default for FRigVMTemplateArgumentType {
    /// Default to the wildcard FRigVMUnknownType matching UE 6.
    fn default() -> Self {
        Self::wildcard()
    }
}

impl FRigVMTemplateArgumentType {
    /// Construct a post-processed template argument type.
    pub fn new(
        cpp_type: impl Into<String>,
        cpp_type_object: Option<type_utils::FRigVMTypeObject>,
    ) -> Self {
        let raw = cpp_type.into();
        let resolved = type_utils::post_process_cpp_type(&raw, cpp_type_object.as_ref());
        Self {
            cpp_type: resolved,
            cpp_type_object,
        }
    }

    /// Construct the scalar wildcard type.
    pub fn wildcard() -> Self {
        Self {
            cpp_type: type_utils::get_wild_card_cpp_type().to_string(),
            cpp_type_object: Some(type_utils::FRigVMTypeObject::script_struct(
                "/Script/RigVM",
                "RigVMUnknownType",
                type_utils::get_wild_card_cpp_type(),
            )),
        }
    }

    /// Construct the array wildcard type.
    pub fn wildcard_array() -> Self {
        Self {
            cpp_type: type_utils::get_wild_card_array_cpp_type(),
            cpp_type_object: Some(type_utils::FRigVMTypeObject::script_struct(
                "/Script/RigVM",
                "RigVMUnknownType",
                type_utils::get_wild_card_cpp_type(),
            )),
        }
    }

    /// Return true when this type carries a non-empty C++ type name.
    pub fn is_valid(&self) -> bool {
        !self.cpp_type.is_empty() && !self.cpp_type.eq_ignore_ascii_case("None")
    }

    /// Return true when this type represents the unknown wildcard struct.
    pub fn is_unknown_type(&self) -> bool {
        self.cpp_type == type_utils::get_wild_card_cpp_type()
    }

    /// Return true when this type is scalar wildcard or array wildcard.
    pub fn is_wild_card(&self) -> bool {
        self.cpp_type == type_utils::get_wild_card_cpp_type()
            || self.cpp_type == type_utils::get_wild_card_array_cpp_type()
    }

    /// Return true when this type is wrapped in TArray<...>.
    pub fn is_array(&self) -> bool {
        type_utils::is_array_type(&self.cpp_type)
    }

    /// Return the base C++ type without one outer TArray<...> wrapper.
    pub fn base_cpp_type(&self) -> String {
        if self.is_array() {
            type_utils::base_type_from_array_type(&self.cpp_type)
        } else {
            self.cpp_type.clone()
        }
    }

    /// Wrap this type in one additional TArray<...> layer.
    pub fn convert_to_array(&mut self) -> &mut Self {
        self.cpp_type = type_utils::array_type_from_base_type(&self.cpp_type);
        self
    }

    /// Strip one TArray<...> layer from this type.
    pub fn convert_to_base_element(&mut self) -> &mut Self {
        self.cpp_type = type_utils::base_type_from_array_type(&self.cpp_type);
        self
    }

    /// Return the path name of the reflected type object, if any.
    pub fn cpp_type_object_path(&self) -> &str {
        self.cpp_type_object
            .as_ref()
            .map_or("", |obj| obj.path_name.as_str())
    }
}

/// Container shape classification across template permutations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ERigVMTemplateArrayType {
    SingleValue,
    ArrayValue,
    ArrayArrayValue,
    Mixed,
    Invalid,
}

/// Built-in type categories matching UE 6 FRigVMTemplateArgument::ETypeCategory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ERigVMTemplateTypeCategory {
    Execute,
    SingleAnyValue,
    ArrayAnyValue,
    ArrayArrayAnyValue,
    SingleSimpleValue,
    ArraySimpleValue,
    ArrayArraySimpleValue,
    SingleMathStructValue,
    ArrayMathStructValue,
    ArrayArrayMathStructValue,
    SingleScriptStructValue,
    ArrayScriptStructValue,
    ArrayArrayScriptStructValue,
    SingleEnumValue,
    ArrayEnumValue,
    ArrayArrayEnumValue,
    SingleObjectValue,
    ArrayObjectValue,
    ArrayArrayObjectValue,
    Invalid,
}

/// Single parameter specification within an FRigVMTemplate.
#[derive(Debug, Clone)]
pub struct FRigVMTemplateArgument {
    pub index: i32,
    pub name: String,
    pub direction: ERigVMPinDirection,
    pub type_indices: Vec<type_utils::TRigVMTypeIndex>,
    pub type_categories: Vec<ERigVMTemplateTypeCategory>,
    pub use_categories: bool,
}

impl FRigVMTemplateArgument {
    /// Construct a template argument backed by explicit type indices.
    pub fn from_types(
        name: impl Into<String>,
        direction: ERigVMPinDirection,
        type_indices: Vec<type_utils::TRigVMTypeIndex>,
    ) -> Self {
        Self {
            index: -1,
            name: name.into(),
            direction,
            type_indices,
            type_categories: Vec::new(),
            use_categories: false,
        }
    }

    /// Construct a template argument backed by dynamic type categories.
    pub fn from_categories(
        name: impl Into<String>,
        direction: ERigVMPinDirection,
        categories: Vec<ERigVMTemplateTypeCategory>,
    ) -> Self {
        Self {
            index: -1,
            name: name.into(),
            direction,
            type_indices: Vec::new(),
            type_categories: categories,
            use_categories: true,
        }
    }

    /// Collect all type indices supported by this argument in permutation order.
    pub fn get_all_types(
        &self,
        registry: &FRigVMRegistryNoLock,
    ) -> Vec<type_utils::TRigVMTypeIndex> {
        if !self.use_categories {
            return self.type_indices.clone();
        }
        let mut out = Vec::new();
        for cat in &self.type_categories {
            out.extend_from_slice(registry.get_types_for_category(*cat));
        }
        out
    }

    /// Look up the type index for a specific permutation slot.
    pub fn get_type_index(
        &self,
        permutation_index: usize,
        registry: &FRigVMRegistryNoLock,
    ) -> Option<type_utils::TRigVMTypeIndex> {
        let all = self.get_all_types(registry);
        if all.len() == 1 {
            Some(all[0])
        } else {
            all.get(permutation_index).copied()
        }
    }

    /// Return true when every active permutation shares one identical type index.
    pub fn is_singleton(
        &self,
        permutation_indices: &[usize],
        registry: &FRigVMRegistryNoLock,
    ) -> bool {
        let all = self.get_all_types(registry);
        if all.is_empty() {
            return false;
        }
        if all.len() == 1 {
            return true;
        }
        if permutation_indices.is_empty() {
            let first = all[0];
            return all.iter().all(|t| *t == first);
        }
        let Some(&first_perm) = permutation_indices.first() else {
            return false;
        };
        let Some(&first_type) = all.get(first_perm) else {
            return false;
        };
        permutation_indices
            .iter()
            .all(|&idx| all.get(idx).copied() == Some(first_type))
    }

    /// Classify whether this argument takes single values, arrays, nested arrays, or a mix.
    pub fn get_array_type(&self, registry: &FRigVMRegistryNoLock) -> ERigVMTemplateArrayType {
        let all = self.get_all_types(registry);
        if all.is_empty() {
            return ERigVMTemplateArrayType::Invalid;
        }
        let mut result = ERigVMTemplateArrayType::Invalid;
        for type_idx in all {
            let dims = registry.get_array_dimensions_for_type(type_idx);
            let current = match dims {
                0 => ERigVMTemplateArrayType::SingleValue,
                1 => ERigVMTemplateArrayType::ArrayValue,
                2 => ERigVMTemplateArrayType::ArrayArrayValue,
                _ => ERigVMTemplateArrayType::Invalid,
            };
            if result == ERigVMTemplateArrayType::Invalid {
                result = current;
            } else if result != current {
                return ERigVMTemplateArrayType::Mixed;
            }
        }
        result
    }
}

/// Argument builder info matching UE 6 FRigVMTemplateArgumentInfo.
#[derive(Debug, Clone)]
pub struct FRigVMTemplateArgumentInfo {
    pub name: String,
    pub direction: ERigVMPinDirection,
    pub type_indices: Vec<type_utils::TRigVMTypeIndex>,
    pub type_categories: Vec<ERigVMTemplateTypeCategory>,
}

impl FRigVMTemplateArgumentInfo {
    /// Construct an argument info with explicit type indices.
    pub fn from_types(
        name: impl Into<String>,
        direction: ERigVMPinDirection,
        type_indices: Vec<type_utils::TRigVMTypeIndex>,
    ) -> Self {
        Self {
            name: name.into(),
            direction,
            type_indices,
            type_categories: Vec::new(),
        }
    }

    /// Construct an argument info with type categories.
    pub fn from_categories(
        name: impl Into<String>,
        direction: ERigVMPinDirection,
        type_categories: Vec<ERigVMTemplateTypeCategory>,
    ) -> Self {
        Self {
            name: name.into(),
            direction,
            type_indices: Vec::new(),
            type_categories,
        }
    }

    /// Convert this descriptor into a live template argument.
    pub fn to_argument(&self) -> FRigVMTemplateArgument {
        if !self.type_categories.is_empty() {
            FRigVMTemplateArgument::from_categories(
                self.name.clone(),
                self.direction,
                self.type_categories.clone(),
            )
        } else {
            FRigVMTemplateArgument::from_types(
                self.name.clone(),
                self.direction,
                self.type_indices.clone(),
            )
        }
    }
}

/// Polymorphic RigVM function template matching UE 6 FRigVMTemplate.
#[derive(Debug, Default, Clone)]
pub struct FRigVMTemplate {
    pub index: i32,
    pub notation: String,
    pub execute_context_struct: String,
    pub arguments: Vec<FRigVMTemplateArgument>,
    pub execute_arguments: Vec<FRigVMExecuteArgument>,
    pub permutations: Vec<i32>,
    pub types_hash_to_permutation: BTreeMap<u32, usize>,
    pub uses_dispatch: bool,
    pub ignored_types: Vec<type_utils::TRigVMTypeIndex>,
}

impl FRigVMTemplate {
    /// Return true when a pin direction is eligible to appear in a template notation.
    pub fn is_valid_argument_for_template(direction: ERigVMPinDirection) -> bool {
        matches!(
            direction,
            ERigVMPinDirection::Input
                | ERigVMPinDirection::Output
                | ERigVMPinDirection::IO
                | ERigVMPinDirection::Visible
        )
    }

    /// Return the UE 6 notation prefix string for a pin direction.
    pub fn get_direction_prefix(direction: ERigVMPinDirection) -> &'static str {
        match direction {
            ERigVMPinDirection::Input => "in ",
            ERigVMPinDirection::Output => "out ",
            ERigVMPinDirection::IO => "io ",
            ERigVMPinDirection::Visible => "in ",
            ERigVMPinDirection::Hidden | ERigVMPinDirection::Invalid => "",
        }
    }

    /// Format a single argument notation fragment such as "in A" or "out Result".
    pub fn get_argument_notation(name: &str, direction: ERigVMPinDirection) -> String {
        format!("{}{name}", Self::get_direction_prefix(direction))
    }

    /// Compute template notation such as "Add(in A,in B,out Result)" from argument infos.
    pub fn compute_notation_from_infos(
        template_name: &str,
        infos: &[FRigVMTemplateArgumentInfo],
    ) -> String {
        let arg_notations: Vec<String> = infos
            .iter()
            .filter(|info| Self::is_valid_argument_for_template(info.direction))
            .map(|info| Self::get_argument_notation(&info.name, info.direction))
            .collect();
        make_template_notation(template_name, &arg_notations)
    }

    /// Construct a template from its name and argument infos.
    pub fn from_infos(
        template_name: &str,
        infos: &[FRigVMTemplateArgumentInfo],
        uses_dispatch: bool,
        registry: &FRigVMRegistryNoLock,
    ) -> Self {
        let mut arguments = Vec::new();
        for (idx, info) in infos.iter().enumerate() {
            if Self::is_valid_argument_for_template(info.direction) {
                let mut arg = info.to_argument();
                arg.index = idx as i32;
                arguments.push(arg);
            }
        }
        let notation = Self::compute_notation_from_infos(template_name, infos);
        let num_perms = arguments
            .iter()
            .map(|arg| arg.get_all_types(registry).len())
            .max()
            .unwrap_or(0);
        let mut template = Self {
            index: -1,
            notation,
            execute_context_struct: "FRigVMExecuteContext".to_string(),
            arguments,
            execute_arguments: Vec::new(),
            permutations: vec![-1; num_perms],
            types_hash_to_permutation: BTreeMap::new(),
            uses_dispatch,
            ignored_types: Vec::new(),
        };
        template.recompute_types_hash_to_permutations(registry);
        template
    }

    /// Return true when this template has a non-empty notation.
    pub fn is_valid(&self) -> bool {
        !self.notation.is_empty()
    }

    /// Return the template name prefix before "(".
    pub fn get_name(&self) -> &str {
        self.notation
            .split_once('(')
            .map_or(self.notation.as_str(), |(name, _)| name)
    }

    /// Look up a template argument by name.
    pub fn find_argument(&self, argument_name: &str) -> Option<&FRigVMTemplateArgument> {
        self.arguments.iter().find(|arg| arg.name == argument_name)
    }

    /// Merge a single-permutation template with identical notation and execute context.
    pub fn merge(&mut self, other: &Self, registry: &FRigVMRegistryNoLock) -> bool {
        if !self.is_valid()
            || !other.is_valid()
            || self.notation != other.notation
            || self.execute_context_struct != other.execute_context_struct
            || other.permutations.len() != 1
            || self.arguments.len() != other.arguments.len()
        {
            return false;
        }
        for perm_idx in 0..self.permutations.len() {
            let matching = self
                .arguments
                .iter()
                .zip(&other.arguments)
                .filter(|(a, b)| {
                    a.get_type_index(perm_idx, registry) == b.get_type_index(0, registry)
                })
                .count();
            if matching == self.arguments.len() {
                return false;
            }
        }
        for (dst_arg, src_arg) in self.arguments.iter_mut().zip(&other.arguments) {
            let Some(other_type) = src_arg.get_type_index(0, registry) else {
                return false;
            };
            dst_arg.type_indices.push(other_type);
        }
        self.permutations.push(other.permutations[0]);
        self.recompute_types_hash_to_permutations(registry);
        true
    }

    /// Compute the deterministic hash of a complete non-wildcard argument type map.
    pub fn get_types_hash_from_types(
        &self,
        types: &FRigVMTemplateTypeMap,
        registry: &FRigVMRegistryNoLock,
    ) -> u32 {
        if types.len() != self.arguments.len() {
            return 0;
        }
        if types.values().any(|&t| registry.is_wild_card_type(t)) {
            return 0;
        }
        let mut hash = 0u32;
        for arg in &self.arguments {
            let Some(&arg_type) = types.get(&arg.name) else {
                return 0;
            };
            hash = hash_combine_u32(hash, arg_type as u32);
        }
        hash
    }

    /// Rebuild the hash-to-permutation lookup table for all valid permutations.
    pub fn recompute_types_hash_to_permutations(&mut self, registry: &FRigVMRegistryNoLock) {
        self.types_hash_to_permutation.clear();
        for perm_idx in 0..self.permutations.len() {
            let map = self.get_types_for_permutation(perm_idx, registry);
            let h = self.get_types_hash_from_types(&map, registry);
            if h != 0 {
                self.types_hash_to_permutation.insert(h, perm_idx);
            }
        }
    }

    /// Return the resolved argument type map for a given permutation index.
    pub fn get_types_for_permutation(
        &self,
        permutation_index: usize,
        registry: &FRigVMRegistryNoLock,
    ) -> FRigVMTemplateTypeMap {
        let mut out = FRigVMTemplateTypeMap::new();
        for arg in &self.arguments {
            let Some(type_idx) = arg.get_type_index(permutation_index, registry) else {
                out.clear();
                return out;
            };
            if self.ignored_types.contains(&type_idx) {
                out.clear();
                return out;
            }
            out.insert(arg.name.clone(), type_idx);
        }
        out
    }

    /// Resolve partial or full argument types to matching permutation indices.
    pub fn resolve(
        &self,
        in_out_types: &mut FRigVMTemplateTypeMap,
        out_permutation_indices: &mut Vec<usize>,
        allow_floating_point_casts: bool,
        registry: &FRigVMRegistryNoLock,
    ) -> bool {
        let input_types = std::mem::take(in_out_types);
        out_permutation_indices.clear();
        out_permutation_indices.extend(0..self.permutations.len());

        for arg in &self.arguments {
            let input_type = input_types.get(&arg.name).copied();
            if arg.is_singleton(&[], registry) {
                let Some(single_type) = arg.get_type_index(0, registry) else {
                    out_permutation_indices.clear();
                    return false;
                };
                if let Some(in_t) = input_type
                    && !registry.is_wild_card_type(in_t)
                    && !registry.can_match_types(in_t, single_type, allow_floating_point_casts)
                {
                    out_permutation_indices.clear();
                    return false;
                }
                in_out_types.insert(arg.name.clone(), single_type);
                continue;
            }
            if let Some(in_t) = input_type {
                let all_types = arg.get_all_types(registry);
                let mut matched_type = in_t;
                let mut found_match = false;
                let mut found_perfect = false;
                let mut keep = vec![false; all_types.len()];
                for (perm_idx, &ty) in all_types.iter().enumerate() {
                    let matches = !self.ignored_types.contains(&ty)
                        && registry.can_match_types(ty, in_t, allow_floating_point_casts);
                    keep[perm_idx] = matches;
                    if matches {
                        found_match = true;
                        if !found_perfect {
                            matched_type = ty;
                            if ty == in_t {
                                found_perfect = true;
                            }
                        }
                    }
                }
                out_permutation_indices.retain(|&idx| keep.get(idx).copied().unwrap_or(false));
                if found_match {
                    in_out_types.insert(arg.name.clone(), matched_type);
                    continue;
                }
            }
            let wildcard = match arg.get_array_type(registry) {
                ERigVMTemplateArrayType::ArrayValue => registry.type_index().wild_card_array,
                ERigVMTemplateArrayType::Mixed => {
                    if input_type.is_some_and(|t| registry.is_array_type(t)) {
                        registry.type_index().wild_card_array
                    } else {
                        registry.type_index().wild_card
                    }
                }
                _ => registry.type_index().wild_card,
            };
            in_out_types.insert(arg.name.clone(), wildcard);
        }

        if out_permutation_indices.len() == 1 {
            let perm = out_permutation_indices[0];
            in_out_types.clear();
            for arg in &self.arguments {
                if let Some(ty) = arg.get_type_index(perm, registry) {
                    in_out_types.insert(arg.name.clone(), ty);
                }
            }
        } else if out_permutation_indices.len() > 1 {
            for arg in &self.arguments {
                if arg.is_singleton(out_permutation_indices, registry)
                    && let Some(ty) = arg.get_type_index(out_permutation_indices[0], registry)
                {
                    in_out_types.insert(arg.name.clone(), ty);
                }
            }
        }
        !out_permutation_indices.is_empty()
    }

    /// Resolve types to a single unambiguous permutation index.
    pub fn fully_resolve(
        &self,
        in_out_types: &mut FRigVMTemplateTypeMap,
        registry: &FRigVMRegistryNoLock,
    ) -> Option<usize> {
        let mut perms = Vec::new();
        self.resolve(in_out_types, &mut perms, false, registry);
        if perms.len() == 1 {
            Some(perms[0])
        } else {
            None
        }
    }

    /// Resolve a single updated argument type while preserving as many existing bindings as valid.
    pub fn resolve_argument(
        &self,
        argument_name: &str,
        type_index: type_utils::TRigVMTypeIndex,
        in_out_types: &mut FRigVMTemplateTypeMap,
        registry: &FRigVMRegistryNoLock,
    ) -> bool {
        let strip_wildcards = |map: &FRigVMTemplateTypeMap| -> FRigVMTemplateTypeMap {
            map.iter()
                .filter(|(_, t)| !registry.is_wild_card_type(**t))
                .map(|(k, v)| (k.clone(), *v))
                .collect()
        };
        let original = strip_wildcards(in_out_types);
        let mut resolved = FRigVMTemplateTypeMap::new();
        resolved.insert(argument_name.to_string(), type_index);
        let mut perms = Vec::new();
        if !self.resolve(&mut resolved, &mut perms, true, registry) {
            return false;
        }
        let Some(&resolved_input) = resolved.get(argument_name) else {
            return false;
        };
        if !registry.can_match_types(resolved_input, type_index, true) {
            return false;
        }
        let mut current = strip_wildcards(&resolved);
        let mut remaining: Vec<(String, type_utils::TRigVMTypeIndex)> = original
            .into_iter()
            .filter(|(k, _)| !current.contains_key(k))
            .collect();
        let mut all_ok = true;
        while let Some((key, val)) = remaining.pop() {
            let mut trial = current.clone();
            trial.insert(key, val);
            perms.clear();
            if self.resolve(&mut trial, &mut perms, true, registry) {
                current = strip_wildcards(&trial);
                remaining.retain(|(k, _)| !current.contains_key(k));
            } else {
                all_ok = false;
            }
        }
        *in_out_types = current;
        all_ok
    }

    /// Parse a comma-separated "Arg:Type" string into a template type map.
    pub fn get_argument_types_from_string(
        &self,
        type_string: &str,
        registry: &FRigVMRegistryNoLock,
    ) -> FRigVMTemplateTypeMap {
        let mut result = FRigVMTemplateTypeMap::new();
        let mut pairs = Vec::new();
        split_string(type_string, ",", &mut pairs);
        for pair in pairs {
            if let Some((arg_name, cpp_type)) = pair.split_once(':') {
                let idx = registry.get_type_index_from_cpp_type(cpp_type.trim());
                if idx != type_utils::RIG_VM_TYPE_INDEX_NONE {
                    result.insert(arg_name.trim().to_string(), idx);
                }
            }
        }
        result
    }

    /// Format a template type map into UE 6 "Arg:Type,..." string notation.
    pub fn get_string_from_argument_types(
        types: &FRigVMTemplateTypeMap,
        registry: &FRigVMRegistryNoLock,
    ) -> String {
        let parts: Vec<String> = types
            .iter()
            .filter_map(|(name, &idx)| {
                registry
                    .get_type(idx)
                    .map(|t| format!("{name}:{}", t.cpp_type))
            })
            .collect();
        join_strings(&parts, ",", None, None)
    }

    /// Record a removed type index so future lookups skip invalidated permutations.
    pub fn handle_type_removal(
        &mut self,
        type_index: type_utils::TRigVMTypeIndex,
        registry: &FRigVMRegistryNoLock,
    ) {
        if !self.ignored_types.contains(&type_index) {
            self.ignored_types.push(type_index);
        }
        self.recompute_types_hash_to_permutations(registry);
    }

    /// Compute a stable hash of the template notation and argument list.
    pub fn type_hash(&self) -> u32 {
        let mut h = hash_str_u32(&self.notation);
        for arg in &self.arguments {
            h = hash_combine_u32(h, hash_str_u32(&arg.name));
            h = hash_combine_u32(h, arg.direction as u32);
        }
        h
    }
}
