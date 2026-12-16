use crate::rig_hierarchy_defines::{ERigMetadataType, FRigElementKey};
use rig_vm::rig_vm_function_math_quaternion::FRigVMRotator;
use rig_vm::rig_vm_variant::FRigVMLinearColor;
use std::collections::BTreeMap;
use ue_core::transform::{FQuat, FTransform};

/// Typed metadata value matching all 20 UE 6 ERigMetadataType variants.
#[derive(Debug, Clone, PartialEq)]
pub enum FRigMetadataValue {
    Bool(bool),
    BoolArray(Vec<bool>),
    Float(f32),
    FloatArray(Vec<f32>),
    Int32(i32),
    Int32Array(Vec<i32>),
    Name(String),
    NameArray(Vec<String>),
    Vector([f64; 3]),
    VectorArray(Vec<[f64; 3]>),
    Rotator(FRigVMRotator),
    RotatorArray(Vec<FRigVMRotator>),
    Quat(FQuat),
    QuatArray(Vec<FQuat>),
    Transform(FTransform),
    TransformArray(Vec<FTransform>),
    LinearColor(FRigVMLinearColor),
    LinearColorArray(Vec<FRigVMLinearColor>),
    RigElementKey(FRigElementKey),
    RigElementKeyArray(Vec<FRigElementKey>),
}

impl FRigMetadataValue {
    /// Return the UE 6 ERigMetadataType tag matching this value.
    pub fn metadata_type(&self) -> ERigMetadataType {
        match self {
            Self::Bool(_) => ERigMetadataType::Bool,
            Self::BoolArray(_) => ERigMetadataType::BoolArray,
            Self::Float(_) => ERigMetadataType::Float,
            Self::FloatArray(_) => ERigMetadataType::FloatArray,
            Self::Int32(_) => ERigMetadataType::Int32,
            Self::Int32Array(_) => ERigMetadataType::Int32Array,
            Self::Name(_) => ERigMetadataType::Name,
            Self::NameArray(_) => ERigMetadataType::NameArray,
            Self::Vector(_) => ERigMetadataType::Vector,
            Self::VectorArray(_) => ERigMetadataType::VectorArray,
            Self::Rotator(_) => ERigMetadataType::Rotator,
            Self::RotatorArray(_) => ERigMetadataType::RotatorArray,
            Self::Quat(_) => ERigMetadataType::Quat,
            Self::QuatArray(_) => ERigMetadataType::QuatArray,
            Self::Transform(_) => ERigMetadataType::Transform,
            Self::TransformArray(_) => ERigMetadataType::TransformArray,
            Self::LinearColor(_) => ERigMetadataType::LinearColor,
            Self::LinearColorArray(_) => ERigMetadataType::LinearColorArray,
            Self::RigElementKey(_) => ERigMetadataType::RigElementKey,
            Self::RigElementKeyArray(_) => ERigMetadataType::RigElementKeyArray,
        }
    }

    /// Return true when this metadata holds an array payload.
    pub fn is_array(&self) -> bool {
        matches!(
            self,
            Self::BoolArray(_)
                | Self::FloatArray(_)
                | Self::Int32Array(_)
                | Self::NameArray(_)
                | Self::VectorArray(_)
                | Self::RotatorArray(_)
                | Self::QuatArray(_)
                | Self::TransformArray(_)
                | Self::LinearColorArray(_)
                | Self::RigElementKeyArray(_)
        )
    }

    /// Construct a default value for a given ERigMetadataType.
    pub fn default_for_type(metadata_type: ERigMetadataType) -> Option<Self> {
        Some(match metadata_type {
            ERigMetadataType::Bool => Self::Bool(false),
            ERigMetadataType::BoolArray => Self::BoolArray(Vec::new()),
            ERigMetadataType::Float => Self::Float(0.0),
            ERigMetadataType::FloatArray => Self::FloatArray(Vec::new()),
            ERigMetadataType::Int32 => Self::Int32(0),
            ERigMetadataType::Int32Array => Self::Int32Array(Vec::new()),
            ERigMetadataType::Name => Self::Name(String::new()),
            ERigMetadataType::NameArray => Self::NameArray(Vec::new()),
            ERigMetadataType::Vector => Self::Vector([0.0; 3]),
            ERigMetadataType::VectorArray => Self::VectorArray(Vec::new()),
            ERigMetadataType::Rotator => Self::Rotator(FRigVMRotator::default()),
            ERigMetadataType::RotatorArray => Self::RotatorArray(Vec::new()),
            ERigMetadataType::Quat => Self::Quat(FQuat([0.0, 0.0, 0.0, 1.0])),
            ERigMetadataType::QuatArray => Self::QuatArray(Vec::new()),
            ERigMetadataType::Transform => Self::Transform(FTransform::identity()),
            ERigMetadataType::TransformArray => Self::TransformArray(Vec::new()),
            ERigMetadataType::LinearColor => Self::LinearColor(FRigVMLinearColor::WHITE),
            ERigMetadataType::LinearColorArray => Self::LinearColorArray(Vec::new()),
            ERigMetadataType::RigElementKey => Self::RigElementKey(FRigElementKey::default()),
            ERigMetadataType::RigElementKeyArray => Self::RigElementKeyArray(Vec::new()),
            ERigMetadataType::Invalid => return None,
        })
    }
}

/// Named metadata entry stored on an element matching UE 6 FRigBaseMetadata.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigBaseMetadata {
    pub name: String,
    pub value: FRigMetadataValue,
}

impl FRigBaseMetadata {
    /// Construct a named metadata entry.
    pub fn new(name: impl Into<String>, value: FRigMetadataValue) -> Self {
        Self {
            name: name.into(),
            value,
        }
    }

    /// Return the metadata value type tag.
    pub fn metadata_type(&self) -> ERigMetadataType {
        self.value.metadata_type()
    }
}

/// Per-element metadata map matching UE 6 FRigHierarchyMetadataStorage.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigHierarchyMetadataStorage {
    entries: BTreeMap<String, FRigBaseMetadata>,
}

impl FRigHierarchyMetadataStorage {
    /// Clear all metadata entries on this element.
    pub fn reset(&mut self) {
        self.entries.clear();
    }

    /// Look up a metadata entry by case-insensitive name.
    pub fn get(&self, name: &str) -> Option<&FRigBaseMetadata> {
        self.entries.get(&name.to_ascii_lowercase())
    }

    /// Insert or replace a metadata entry, returning true if the value changed.
    pub fn set(&mut self, name: impl Into<String>, value: FRigMetadataValue) -> bool {
        let name_str = name.into();
        let key = name_str.to_ascii_lowercase();
        if let Some(existing) = self.entries.get(&key)
            && existing.value == value
        {
            return false;
        }
        self.entries
            .insert(key, FRigBaseMetadata::new(name_str, value));
        true
    }

    /// Remove a metadata entry by case-insensitive name.
    pub fn remove(&mut self, name: &str) -> bool {
        self.entries.remove(&name.to_ascii_lowercase()).is_some()
    }

    /// Return all metadata names stored on this element.
    pub fn names(&self) -> Vec<String> {
        self.entries.values().map(|m| m.name.clone()).collect()
    }

    /// Return the number of stored metadata entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Return true when no metadata entries are stored.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
