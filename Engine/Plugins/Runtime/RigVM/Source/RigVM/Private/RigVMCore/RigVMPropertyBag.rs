use crate::FRigVMValue;
use crate::rig_vm_property_path::FRigVMPropertyPath;
use crate::rig_vm_string_utils::sanitize_name;
use crate::rig_vm_struct::export_value_to_fully_qualified_text;
use crate::rig_vm_type_utils as type_utils;
use crate::rig_vm_variable_description::FRigVMPropertyDescription;
use std::collections::BTreeMap;

/// Metadata key matching UE 6 FRigVMPropertyDescription::MD_DisplayName.
pub const MD_DISPLAY_NAME: &str = "DisplayName";

/// Result of altering a property bag matching UE 6 EPropertyBagAlterationResult.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EPropertyBagAlterationResult {
    Success,
    NoOperation,
    PropertyNameEmpty,
    PropertyNotFound,
}

/// Sanitize a property name for FRigVMPropertyBag matching UE 6 FRigVMPropertyDescription::SanitizeName.
pub fn sanitize_property_name(name: &str, allow_spaces: bool) -> String {
    let mut out = name.to_string();
    sanitize_name(&mut out, false, allow_spaces, 256, false);
    out
}

/// Return the innermost tail C++ type by stripping TArray<...> / TMap<...> containers.
pub fn get_tail_cpp_type(cpp_type: &str) -> String {
    let mut current = cpp_type.to_string();
    loop {
        if current.starts_with("TArray<") && current.ends_with('>') {
            current = current[7..current.len() - 1].to_string();
        } else if current.starts_with("TMap<") && current.ends_with('>') {
            let inner = &current[5..current.len() - 1];
            if let Some((_, val)) = inner.split_once(',') {
                current = val.trim().to_string();
            } else {
                break;
            }
        } else {
            break;
        }
    }
    current
}

/// Construct a default runtime FRigVMValue for a RigVM C++ type string.
pub fn default_value_for_cpp_type(cpp_type: &str) -> FRigVMValue {
    if type_utils::is_array_type(cpp_type) {
        return FRigVMValue::Array(Vec::new());
    }
    match cpp_type {
        type_utils::BOOL_TYPE => FRigVMValue::Bool(false),
        type_utils::INT32_TYPE | type_utils::INT_TYPE | type_utils::INT64_TYPE => {
            FRigVMValue::Int(0)
        }
        type_utils::UINT8_TYPE | type_utils::UINT32_TYPE | type_utils::UINT64_TYPE => {
            FRigVMValue::UInt(0)
        }
        type_utils::FLOAT_TYPE => FRigVMValue::Float(0.0),
        type_utils::DOUBLE_TYPE => FRigVMValue::Double(0.0),
        type_utils::FNAME_TYPE | type_utils::FSTRING_TYPE | type_utils::FTEXT_TYPE => {
            FRigVMValue::Name(String::new())
        }
        _ => FRigVMValue::Struct(BTreeMap::new()),
    }
}

/// Parse text into a runtime FRigVMValue matching its existing type shape.
pub fn parse_value_from_string(existing: &FRigVMValue, text: &str) -> Option<FRigVMValue> {
    let trimmed = text.trim();
    match existing {
        FRigVMValue::Bool(_) => {
            if trimmed.eq_ignore_ascii_case("true") || trimmed == "1" {
                Some(FRigVMValue::Bool(true))
            } else if trimmed.eq_ignore_ascii_case("false") || trimmed == "0" {
                Some(FRigVMValue::Bool(false))
            } else {
                None
            }
        }
        FRigVMValue::Int(_) => trimmed.parse::<i32>().ok().map(FRigVMValue::Int),
        FRigVMValue::UInt(_) => trimmed.parse::<u32>().ok().map(FRigVMValue::UInt),
        FRigVMValue::Float(_) => trimmed.parse::<f32>().ok().map(FRigVMValue::Float),
        FRigVMValue::Double(_) => trimmed.parse::<f64>().ok().map(FRigVMValue::Double),
        FRigVMValue::Name(_) => Some(FRigVMValue::Name(trimmed.trim_matches('"').to_string())),
        FRigVMValue::Array(_) | FRigVMValue::Struct(_) => None,
    }
}

/// Convert a numeric FRigVMValue across scalar types when a property changes type.
fn convert_numeric_value(old: &FRigVMValue, new_template: &FRigVMValue) -> Option<FRigVMValue> {
    let as_f64 = match old {
        FRigVMValue::Bool(v) => f64::from(u8::from(*v)),
        FRigVMValue::Int(v) => f64::from(*v),
        FRigVMValue::UInt(v) => f64::from(*v),
        FRigVMValue::Float(v) => f64::from(*v),
        FRigVMValue::Double(v) => *v,
        _ => return None,
    };
    match new_template {
        FRigVMValue::Bool(_) => Some(FRigVMValue::Bool(as_f64 != 0.0)),
        FRigVMValue::Int(_) => Some(FRigVMValue::Int(as_f64 as i32)),
        FRigVMValue::UInt(_) => Some(FRigVMValue::UInt(as_f64.max(0.0) as u32)),
        FRigVMValue::Float(_) => Some(FRigVMValue::Float(as_f64 as f32)),
        FRigVMValue::Double(_) => Some(FRigVMValue::Double(as_f64)),
        _ => None,
    }
}

/// Dynamic typed property bag backing RigVM memory storage matching UE 6 FRigVMPropertyBag.
#[derive(Debug, Default, Clone)]
pub struct FRigVMPropertyBag {
    descriptions: Vec<FRigVMPropertyDescription>,
    values: Vec<FRigVMValue>,
    name_to_index: BTreeMap<String, usize>,
}

impl FRigVMPropertyBag {
    /// Create an empty RigVM property bag.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add or replace properties, converting existing numeric values when types change.
    pub fn add_properties(&mut self, incoming: &[FRigVMPropertyDescription]) {
        for desc in incoming {
            if !desc.is_valid() {
                continue;
            }
            let mut value = default_value_for_cpp_type(&desc.cpp_type);
            if !desc.default_value.is_empty()
                && let Some(parsed) = parse_value_from_string(&value, &desc.default_value)
            {
                value = parsed;
            }
            if let Some(&existing_idx) = self.name_to_index.get(&desc.name) {
                if let Some(converted) = convert_numeric_value(&self.values[existing_idx], &value) {
                    value = converted;
                }
                self.descriptions[existing_idx] = desc.clone();
                self.values[existing_idx] = value;
            } else {
                let idx = self.descriptions.len();
                self.name_to_index.insert(desc.name.clone(), idx);
                self.descriptions.push(desc.clone());
                self.values.push(value);
            }
        }
    }

    /// Remove a property by name and rebuild the name index.
    pub fn remove_property_by_name(&mut self, name: &str) -> EPropertyBagAlterationResult {
        if name.is_empty() {
            return EPropertyBagAlterationResult::PropertyNameEmpty;
        }
        let Some(idx) = self.name_to_index.remove(name) else {
            return EPropertyBagAlterationResult::PropertyNotFound;
        };
        self.descriptions.remove(idx);
        self.values.remove(idx);
        self.refresh();
        EPropertyBagAlterationResult::Success
    }

    /// Rebuild the internal name-to-index lookup table.
    pub fn refresh(&mut self) {
        self.name_to_index.clear();
        for (idx, desc) in self.descriptions.iter().enumerate() {
            self.name_to_index.insert(desc.name.clone(), idx);
        }
    }

    /// Return the number of stored properties.
    pub fn num(&self) -> usize {
        self.descriptions.len()
    }

    /// Return true when index refers to a valid property slot.
    pub fn is_valid_index(&self, index: usize) -> bool {
        index < self.descriptions.len()
    }

    /// Return all property descriptions.
    pub fn descriptions(&self) -> &[FRigVMPropertyDescription] {
        &self.descriptions
    }

    /// Look up the slot index for a property name.
    pub fn get_property_index_by_name(&self, name: &str) -> Option<usize> {
        self.name_to_index.get(name).copied()
    }

    /// Return true when the property at index is a TArray.
    pub fn is_array(&self, index: usize) -> bool {
        self.descriptions
            .get(index)
            .is_some_and(|d| type_utils::is_array_type(&d.cpp_type))
    }

    /// Borrow the value at a property index.
    pub fn get_value(&self, index: usize) -> Option<&FRigVMValue> {
        self.values.get(index)
    }

    /// Mutably borrow the value at a property index.
    pub fn get_value_mut(&mut self, index: usize) -> Option<&mut FRigVMValue> {
        self.values.get_mut(index)
    }

    /// Borrow the value at a property index traversed along a property path.
    pub fn get_value_at_path(
        &self,
        index: usize,
        path: &FRigVMPropertyPath,
    ) -> Option<&FRigVMValue> {
        path.resolve_value(self.get_value(index)?)
    }

    /// Export a property's current runtime value as UE 6 text.
    pub fn get_data_as_string(&self, index: usize) -> String {
        self.values.get(index).map_or_else(String::new, |v| {
            export_value_to_fully_qualified_text(v, false)
        })
    }

    /// Parse and assign a property's value from text.
    pub fn set_data_from_string(&mut self, index: usize, value_text: &str) -> bool {
        let Some(slot) = self.values.get_mut(index) else {
            return false;
        };
        let Some(parsed) = parse_value_from_string(slot, value_text) else {
            return false;
        };
        *slot = parsed;
        true
    }

    /// Collect all user-defined type object dependencies referenced by stored properties.
    pub fn get_user_defined_dependencies(&self) -> Vec<type_utils::FRigVMTypeObject> {
        self.descriptions
            .iter()
            .filter_map(|d| d.cpp_type_object.clone())
            .filter(|obj| {
                obj.kind == type_utils::ERigVMTypeObjectKind::UserDefinedStruct
                    || (obj.kind == type_utils::ERigVMTypeObjectKind::Enum
                        && obj.cpp_type.is_empty())
            })
            .collect()
    }

    /// Copy one property value into another compatible slot, supporting float/double conversion.
    pub fn copy_property(target: &mut FRigVMValue, source: &FRigVMValue) -> bool {
        match (target, source) {
            (FRigVMValue::Bool(d), FRigVMValue::Bool(s)) => {
                *d = *s;
                true
            }
            (FRigVMValue::Int(d), FRigVMValue::Int(s)) => {
                *d = *s;
                true
            }
            (FRigVMValue::UInt(d), FRigVMValue::UInt(s)) => {
                *d = *s;
                true
            }
            (FRigVMValue::Float(d), FRigVMValue::Float(s)) => {
                *d = *s;
                true
            }
            (FRigVMValue::Double(d), FRigVMValue::Double(s)) => {
                *d = *s;
                true
            }
            (FRigVMValue::Float(d), FRigVMValue::Double(s)) => {
                *d = *s as f32;
                true
            }
            (FRigVMValue::Double(d), FRigVMValue::Float(s)) => {
                *d = f64::from(*s);
                true
            }
            (FRigVMValue::Name(d), FRigVMValue::Name(s)) => {
                *d = s.clone();
                true
            }
            (FRigVMValue::Array(d), FRigVMValue::Array(s)) => {
                *d = s.clone();
                true
            }
            (FRigVMValue::Struct(d), FRigVMValue::Struct(s)) => {
                *d = s.clone();
                true
            }
            _ => false,
        }
    }
}
