use crate::movie_scene_control_rig_space_channel::FMovieSceneControlRigSpaceBaseKey;
use ue_core::transform::FTransform;

/// Control parameter category stored inside FControlRigParameterValues matching UE 6 EControlRigControlType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EControlRigControlType {
    #[default]
    Space = 0,
    ParameterBool = 1,
    ParameterEnum = 2,
    ParameterInteger = 3,
    ParameterScalar = 4,
    ParameterVector = 5,
    ParameterTransform = 6,
    Num = 7,
}

/// Entry relocation policy matching UE 6 EControlRigParameterBufferIndexStability.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EControlRigParameterBufferIndexStability {
    #[default]
    Stable = 0,
    Unstable = 1,
}

/// Typed value stored in a MovieScene ControlRig parameter buffer.
#[derive(Debug, Clone, PartialEq)]
pub enum FControlRigParameterTypedValue {
    Space(FMovieSceneControlRigSpaceBaseKey),
    Bool(bool),
    Enum(u8),
    Integer(i32),
    Scalar(f32),
    Vector([f32; 3]),
    Transform(FTransform),
}

impl FControlRigParameterTypedValue {
    /// Return the EControlRigControlType corresponding to this variant.
    pub fn control_type(&self) -> EControlRigControlType {
        match self {
            Self::Space(_) => EControlRigControlType::Space,
            Self::Bool(_) => EControlRigControlType::ParameterBool,
            Self::Enum(_) => EControlRigControlType::ParameterEnum,
            Self::Integer(_) => EControlRigControlType::ParameterInteger,
            Self::Scalar(_) => EControlRigControlType::ParameterScalar,
            Self::Vector(_) => EControlRigControlType::ParameterVector,
            Self::Transform(_) => EControlRigControlType::ParameterTransform,
        }
    }
}

/// Contiguous parallel-array name/value store for one control type matching UE 6 FControlRigParameterValueHeader.
#[derive(Debug, Clone)]
pub struct FControlRigParameterValueHeader {
    pub control_type: EControlRigControlType,
    pub index_stability: EControlRigParameterBufferIndexStability,
    names: Vec<String>,
    values: Vec<FControlRigParameterTypedValue>,
}

impl FControlRigParameterValueHeader {
    /// Construct an empty parameter header for `control_type`.
    pub fn new(
        control_type: EControlRigControlType,
        index_stability: EControlRigParameterBufferIndexStability,
    ) -> Self {
        Self {
            control_type,
            index_stability,
            names: Vec::new(),
            values: Vec::new(),
        }
    }

    /// Clear all stored parameter names and values.
    pub fn reset(&mut self) {
        self.names.clear();
        self.values.clear();
    }

    /// Return the number of stored entries.
    pub fn num(&self) -> usize {
        self.names.len()
    }

    /// Borrow all stored parameter names.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// Borrow all stored parameter values.
    pub fn values(&self) -> &[FControlRigParameterTypedValue] {
        &self.values
    }

    /// Find the index of `name` using binary search (Unstable) or linear scan (Stable).
    pub fn find(&self, name: &str) -> Option<usize> {
        if self.index_stability == EControlRigParameterBufferIndexStability::Unstable {
            self.names.binary_search_by(|n| n.as_str().cmp(name)).ok()
        } else {
            self.names.iter().position(|n| n == name)
        }
    }

    /// Return true when `name` is present in this header.
    pub fn contains(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    /// Insert or update `name` with `value`, preserving sorted order in Unstable mode.
    pub fn add(&mut self, name: impl Into<String>, value: FControlRigParameterTypedValue) -> usize {
        let name = name.into();
        if self.index_stability == EControlRigParameterBufferIndexStability::Unstable {
            match self.names.binary_search(&name) {
                Ok(idx) => {
                    self.values[idx] = value;
                    idx
                }
                Err(idx) => {
                    self.names.insert(idx, name);
                    self.values.insert(idx, value);
                    idx
                }
            }
        } else if let Some(idx) = self.find(&name) {
            self.values[idx] = value;
            idx
        } else {
            let idx = self.names.len();
            self.names.push(name);
            self.values.push(value);
            idx
        }
    }

    /// Remove `name` if present.
    pub fn remove(&mut self, name: &str) -> bool {
        let Some(idx) = self.find(name) else {
            return false;
        };
        self.names.remove(idx);
        self.values.remove(idx);
        true
    }

    /// Retrieve the value stored at `index`.
    pub fn get(&self, index: usize) -> Option<&FControlRigParameterTypedValue> {
        self.values.get(index)
    }
}

/// Multi-type parameter buffer grouping headers by EControlRigControlType matching UE 6 FControlRigParameterValues.
#[derive(Debug, Clone)]
pub struct FControlRigParameterValues {
    pub index_stability: EControlRigParameterBufferIndexStability,
    pub headers: Vec<FControlRigParameterValueHeader>,
}

impl Default for FControlRigParameterValues {
    /// Initialize with Stable index stability and one header per EControlRigControlType.
    fn default() -> Self {
        Self::new(EControlRigParameterBufferIndexStability::Stable)
    }
}

impl FControlRigParameterValues {
    /// Construct a parameter buffer with one header per control type.
    pub fn new(index_stability: EControlRigParameterBufferIndexStability) -> Self {
        let types = [
            EControlRigControlType::Space,
            EControlRigControlType::ParameterBool,
            EControlRigControlType::ParameterEnum,
            EControlRigControlType::ParameterInteger,
            EControlRigControlType::ParameterScalar,
            EControlRigControlType::ParameterVector,
            EControlRigControlType::ParameterTransform,
        ];
        let headers = types
            .into_iter()
            .map(|ty| FControlRigParameterValueHeader::new(ty, index_stability))
            .collect();
        Self {
            index_stability,
            headers,
        }
    }

    /// Reset all type headers.
    pub fn reset(&mut self) {
        for h in &mut self.headers {
            h.reset();
        }
    }

    /// Borrow the header for `control_type`.
    pub fn header(
        &self,
        control_type: EControlRigControlType,
    ) -> Option<&FControlRigParameterValueHeader> {
        self.headers.get(control_type as usize)
    }

    /// Mutably borrow the header for `control_type`.
    pub fn header_mut(
        &mut self,
        control_type: EControlRigControlType,
    ) -> Option<&mut FControlRigParameterValueHeader> {
        self.headers.get_mut(control_type as usize)
    }

    /// Insert or update a typed parameter value in its matching type header.
    pub fn set_value(&mut self, name: impl Into<String>, value: FControlRigParameterTypedValue) {
        let ty = value.control_type();
        if let Some(h) = self.header_mut(ty) {
            h.add(name, value);
        }
    }

    /// Copy the entry named `parameter_name` from `source` into `self` if found.
    pub fn copy_from(&mut self, source: &Self, parameter_name: &str) -> bool {
        for (idx, src_header) in source.headers.iter().enumerate() {
            if let Some(pos) = src_header.find(parameter_name)
                && let Some(val) = src_header.get(pos)
            {
                self.headers[idx].add(parameter_name, val.clone());
                return true;
            }
        }
        false
    }
}
