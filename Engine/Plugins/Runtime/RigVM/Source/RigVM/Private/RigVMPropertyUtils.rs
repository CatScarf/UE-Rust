use crate::FRigVMValue;
use crate::rig_vm_module::{supports_uinterfaces, supports_uobjects};
use crate::rig_vm_type_utils as type_utils;
use crate::rig_vm_variant::{hash_combine_u32, hash_str_u32};

/// Reflected property kind matching UE 6 FProperty subclasses handled by RigVM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ERigVMPropertyKind {
    Bool,
    Int32,
    Int64,
    UInt8,
    UInt32,
    UInt64,
    Float,
    Double,
    String,
    Name,
    Text,
    Enum(type_utils::FRigVMTypeObject),
    ByteEnum(type_utils::FRigVMTypeObject),
    Struct(type_utils::FRigVMTypeObject),
    Array(Box<ERigVMPropertyKind>),
    Class(type_utils::FRigVMTypeObject),
    Object(type_utils::FRigVMTypeObject),
    Interface(type_utils::FRigVMTypeObject),
    Map {
        key: Box<ERigVMPropertyKind>,
        value: Box<ERigVMPropertyKind>,
    },
    Set(Box<ERigVMPropertyKind>),
    Unsupported,
}

/// Fast non-persistent hash combiner matching UE 6 HashCombineFast.
pub const fn hash_combine_fast(a: u32, b: u32) -> u32 {
    a ^ (b
        .wrapping_add(0x9e37_79b9)
        .wrapping_add(a << 6)
        .wrapping_add(a >> 2))
}

/// Stable serialization-safe hash combiner matching UE 6 HashCombine.
pub const fn hash_combine_stable(a: u32, b: u32) -> u32 {
    hash_combine_u32(a, b)
}

/// Resolve the RigVM C++ type name and optional type object for a reflected property kind.
pub fn get_type_from_property(
    kind: &ERigVMPropertyKind,
) -> (String, Option<type_utils::FRigVMTypeObject>) {
    match kind {
        ERigVMPropertyKind::Bool => (type_utils::BOOL_TYPE.to_string(), None),
        ERigVMPropertyKind::Int32 => (type_utils::INT32_TYPE.to_string(), None),
        ERigVMPropertyKind::Int64 => (type_utils::INT64_TYPE.to_string(), None),
        ERigVMPropertyKind::UInt32 => (type_utils::UINT32_TYPE.to_string(), None),
        ERigVMPropertyKind::UInt64 => (type_utils::UINT64_TYPE.to_string(), None),
        ERigVMPropertyKind::Float => (type_utils::FLOAT_TYPE.to_string(), None),
        ERigVMPropertyKind::Double => (type_utils::DOUBLE_TYPE.to_string(), None),
        ERigVMPropertyKind::String => (type_utils::FSTRING_TYPE.to_string(), None),
        ERigVMPropertyKind::Name => (type_utils::FNAME_TYPE.to_string(), None),
        ERigVMPropertyKind::Text => (type_utils::FTEXT_TYPE.to_string(), None),
        ERigVMPropertyKind::UInt8 => (type_utils::UINT8_TYPE.to_string(), None),
        ERigVMPropertyKind::Enum(e) | ERigVMPropertyKind::ByteEnum(e) => {
            (type_utils::cpp_type_from_enum(e), Some(e.clone()))
        }
        ERigVMPropertyKind::Struct(s) => {
            (type_utils::get_unique_struct_type_name(s), Some(s.clone()))
        }
        ERigVMPropertyKind::Array(inner) => {
            let (inner_name, inner_obj) = get_type_from_property(inner);
            (
                type_utils::array_type_from_base_type(&inner_name),
                inner_obj,
            )
        }
        ERigVMPropertyKind::Class(c) => {
            if supports_uobjects() {
                (
                    format!("TSubclassOf<{}{}>", c.cpp_prefix, c.name),
                    Some(c.clone()),
                )
            } else {
                (String::new(), None)
            }
        }
        ERigVMPropertyKind::Object(o) => {
            if supports_uobjects() {
                (
                    format!("TObjectPtr<{}{}>", o.cpp_prefix, o.name),
                    Some(o.clone()),
                )
            } else {
                (String::new(), None)
            }
        }
        ERigVMPropertyKind::Interface(i) => {
            if supports_uinterfaces() {
                (
                    format!("TScriptInterface<{}{}>", i.cpp_prefix, i.name),
                    Some(i.clone()),
                )
            } else {
                (String::new(), None)
            }
        }
        ERigVMPropertyKind::Map { .. }
        | ERigVMPropertyKind::Set(_)
        | ERigVMPropertyKind::Unsupported => (String::new(), None),
    }
}

/// Check property type compatibility matching UE 6 RigVMTypeUtils::AreCompatible.
pub fn are_properties_compatible(source: &ERigVMPropertyKind, target: &ERigVMPropertyKind) -> bool {
    if source == target {
        return true;
    }
    match (source, target) {
        (ERigVMPropertyKind::Double, ERigVMPropertyKind::Float)
        | (ERigVMPropertyKind::Float, ERigVMPropertyKind::Double)
        | (ERigVMPropertyKind::Enum(_), ERigVMPropertyKind::UInt8)
        | (ERigVMPropertyKind::UInt8, ERigVMPropertyKind::Enum(_))
        | (ERigVMPropertyKind::Enum(_), ERigVMPropertyKind::ByteEnum(_))
        | (ERigVMPropertyKind::ByteEnum(_), ERigVMPropertyKind::Enum(_)) => true,
        (ERigVMPropertyKind::Array(src_inner), ERigVMPropertyKind::Array(dst_inner)) => {
            matches!(
                (src_inner.as_ref(), dst_inner.as_ref()),
                (ERigVMPropertyKind::Double, ERigVMPropertyKind::Float)
                    | (ERigVMPropertyKind::Float, ERigVMPropertyKind::Double)
                    | (ERigVMPropertyKind::Enum(_), ERigVMPropertyKind::UInt8)
                    | (ERigVMPropertyKind::UInt8, ERigVMPropertyKind::Enum(_))
                    | (ERigVMPropertyKind::Enum(_), ERigVMPropertyKind::ByteEnum(_))
                    | (ERigVMPropertyKind::ByteEnum(_), ERigVMPropertyKind::Enum(_))
            )
        }
        _ => false,
    }
}

/// Hash a runtime FRigVMValue recursively using the provided combine function.
fn hash_value_with(value: &FRigVMValue, combine: fn(u32, u32) -> u32) -> u32 {
    match value {
        FRigVMValue::Bool(v) => u32::from(*v),
        FRigVMValue::Int(v) => *v as u32,
        FRigVMValue::UInt(v) => *v,
        FRigVMValue::Float(v) => v.to_bits(),
        FRigVMValue::Double(v) => {
            let bits = v.to_bits();
            combine(bits as u32, (bits >> 32) as u32)
        }
        FRigVMValue::Name(v) => hash_str_u32(v),
        FRigVMValue::Array(items) => {
            let mut h = items.len() as u32;
            for item in items {
                h = combine(h, hash_value_with(item, combine));
            }
            h
        }
        FRigVMValue::Struct(fields) => {
            let mut h = 0u32;
            for field in fields.values() {
                h = combine(h, hash_value_with(field, combine));
            }
            h
        }
    }
}

/// Compute a fast non-persistent 32-bit hash for a RigVM value.
pub fn get_property_hash_fast(value: &FRigVMValue) -> u32 {
    hash_value_with(value, hash_combine_fast)
}

/// Compute a stable serialization-safe 32-bit hash for a RigVM value.
pub fn get_property_hash_stable(value: &FRigVMValue) -> u32 {
    hash_value_with(value, hash_combine_stable)
}
