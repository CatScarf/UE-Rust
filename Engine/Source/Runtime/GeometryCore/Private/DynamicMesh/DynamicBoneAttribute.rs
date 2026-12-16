/// Rigid bone transform `(rotation_xyzw, translation, scale)` used in GeometryCore bone attributes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FMeshBoneTransform {
    pub rotation: [f64; 4],
    pub translation: [f64; 3],
    pub scale: [f64; 3],
}

impl Default for FMeshBoneTransform {
    /// Construct an identity bone transform.
    fn default() -> Self {
        Self {
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

impl FMeshBoneTransform {
    /// Compare two bone transforms within tolerance `eps` matching UE 6 FTransform::Equals.
    pub fn equals(&self, other: &Self, eps: f64) -> bool {
        self.rotation
            .iter()
            .zip(other.rotation.iter())
            .all(|(a, b)| (a - b).abs() <= eps)
            && self
                .translation
                .iter()
                .zip(other.translation.iter())
                .all(|(a, b)| (a - b).abs() <= eps)
            && self
                .scale
                .iter()
                .zip(other.scale.iter())
                .all(|(a, b)| (a - b).abs() <= eps)
    }
}

/// Per-bone attribute array matching UE 6 TDynamicBoneAttributeBase<FDynamicMesh3, T>.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct TDynamicBoneAttributeBase<T> {
    pub attrib_values: Vec<T>,
}

impl<T: Clone + Default + PartialEq> TDynamicBoneAttributeBase<T> {
    /// Construct a bone attribute array initialized with `initial_value`.
    pub fn with_initial(num_bones: usize, initial_value: T) -> Self {
        Self {
            attrib_values: vec![initial_value; num_bones],
        }
    }

    /// Re-initialize the bone array to `num_bones` copies of `initial_value`.
    pub fn initialize(&mut self, num_bones: usize, initial_value: T) {
        self.attrib_values.clear();
        self.attrib_values.resize(num_bones, initial_value);
    }

    /// Resize the bone attribute array using default values.
    pub fn resize(&mut self, num_bones: usize) {
        self.attrib_values.resize(num_bones, T::default());
    }

    /// Return the number of stored bone entries.
    pub fn num(&self) -> usize {
        self.attrib_values.len()
    }

    /// Return true when no bone entries are stored.
    pub fn is_empty(&self) -> bool {
        self.attrib_values.is_empty()
    }

    /// Read the bone attribute at `index`, if in bounds.
    pub fn get_value(&self, index: usize) -> Option<&T> {
        self.attrib_values.get(index)
    }

    /// Set the bone attribute at `index` when in bounds.
    pub fn set_value(&mut self, index: usize, value: T) {
        if let Some(slot) = self.attrib_values.get_mut(index) {
            *slot = value;
        }
    }

    /// Append a new bone attribute entry.
    pub fn append(&mut self, value: T) {
        self.attrib_values.push(value);
    }

    /// Return true when both bone attribute arrays have identical entries.
    pub fn is_same_as(&self, other: &Self) -> bool {
        self.attrib_values == other.attrib_values
    }
}

impl TDynamicBoneAttributeBase<FMeshBoneTransform> {
    /// Compare transform arrays elementwise within `1e-4` tolerance matching UE 6 specialization.
    pub fn is_same_transforms(&self, other: &Self) -> bool {
        if self.attrib_values.len() != other.attrib_values.len() {
            return false;
        }
        self.attrib_values
            .iter()
            .zip(other.attrib_values.iter())
            .all(|(a, b)| a.equals(b, 1e-4))
    }
}

pub type FDynamicMeshBoneNameAttribute = TDynamicBoneAttributeBase<String>;
pub type FDynamicMeshBoneParentIndexAttribute = TDynamicBoneAttributeBase<i32>;
pub type FDynamicMeshBoneColorAttribute = TDynamicBoneAttributeBase<[f32; 4]>;
pub type FDynamicMeshBonePoseAttribute = TDynamicBoneAttributeBase<FMeshBoneTransform>;
