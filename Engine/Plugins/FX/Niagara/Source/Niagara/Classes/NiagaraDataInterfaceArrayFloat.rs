/// Edit presentation mode for vector 2D arrays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraVector2DArrayEditMode {
    #[default]
    List,
    Points,
    Polyline,
    Polygon,
}

/// Float array data interface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraDataInterfaceArrayFloat {
    pub float_data: Vec<f32>,
}

impl UNiagaraDataInterfaceArrayFloat {
    /// Create an empty float array.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the array contents.
    pub fn set_variant_array_data(&mut self, in_array_data: &[f32]) {
        self.float_data = in_array_data.to_vec();
    }

    /// Set one float value and optionally grow the array to fit.
    pub fn set_variant_array_value(&mut self, index: usize, value: f32, b_size_to_fit: bool) {
        if index >= self.float_data.len() {
            if !b_size_to_fit {
                return;
            }
            self.float_data.resize(index + 1, 0.0);
        }
        self.float_data[index] = value;
    }

    /// Return the float array.
    pub fn get_array_reference(&self) -> &[f32] {
        &self.float_data
    }

    /// Return the mutable float array.
    pub fn get_array_reference_mut(&mut self) -> &mut Vec<f32> {
        &mut self.float_data
    }
}

/// Vector 2D array data interface with authoring canvas settings.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceArrayFloat2 {
    pub edit_mode: ENiagaraVector2DArrayEditMode,
    pub canvas_origin: [f32; 2],
    pub canvas_extents: [f32; 2],
    pub internal_float_data: Vec<[f32; 2]>,
}

impl Default for UNiagaraDataInterfaceArrayFloat2 {
    /// Create an empty vector 2D array with default canvas extents.
    fn default() -> Self {
        Self {
            edit_mode: ENiagaraVector2DArrayEditMode::List,
            canvas_origin: [0.0, 0.0],
            canvas_extents: [1.0, 1.0],
            internal_float_data: Vec::new(),
        }
    }
}

impl UNiagaraDataInterfaceArrayFloat2 {
    /// Create an empty vector 2D array.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the vector 2D array contents.
    pub fn set_variant_array_data(&mut self, in_array_data: &[[f32; 2]]) {
        self.internal_float_data = in_array_data.to_vec();
    }

    /// Return the vector 2D array.
    pub fn get_array_reference(&self) -> &[[f32; 2]] {
        &self.internal_float_data
    }

    /// Return the mutable vector 2D array.
    pub fn get_array_reference_mut(&mut self) -> &mut Vec<[f32; 2]> {
        &mut self.internal_float_data
    }
}

/// Vector 3D array data interface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraDataInterfaceArrayFloat3 {
    pub internal_float_data: Vec<[f32; 3]>,
}

impl UNiagaraDataInterfaceArrayFloat3 {
    /// Create an empty vector 3D array.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the vector 3D array contents.
    pub fn set_variant_array_data(&mut self, in_array_data: &[[f32; 3]]) {
        self.internal_float_data = in_array_data.to_vec();
    }

    /// Return the vector 3D array.
    pub fn get_array_reference(&self) -> &[[f32; 3]] {
        &self.internal_float_data
    }

    /// Return the mutable vector 3D array.
    pub fn get_array_reference_mut(&mut self) -> &mut Vec<[f32; 3]> {
        &mut self.internal_float_data
    }
}

/// Position array data interface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraDataInterfaceArrayPosition {
    pub position_data: Vec<[f32; 3]>,
}

impl UNiagaraDataInterfaceArrayPosition {
    /// Create an empty position array.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the position array contents.
    pub fn set_variant_array_data(&mut self, in_array_data: &[[f32; 3]]) {
        self.position_data = in_array_data.to_vec();
    }

    /// Return the position array.
    pub fn get_array_reference(&self) -> &[[f32; 3]] {
        &self.position_data
    }
}

/// Vector 4D array data interface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraDataInterfaceArrayFloat4 {
    pub internal_float_data: Vec<[f32; 4]>,
}

impl UNiagaraDataInterfaceArrayFloat4 {
    /// Create an empty vector 4D array.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the vector 4D array contents.
    pub fn set_variant_array_data(&mut self, in_array_data: &[[f32; 4]]) {
        self.internal_float_data = in_array_data.to_vec();
    }

    /// Return the vector 4D array.
    pub fn get_array_reference(&self) -> &[[f32; 4]] {
        &self.internal_float_data
    }
}

/// Color array data interface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraDataInterfaceArrayColor {
    pub color_data: Vec<[f32; 4]>,
}

impl UNiagaraDataInterfaceArrayColor {
    /// Create an empty color array.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the color array contents.
    pub fn set_variant_array_data(&mut self, in_array_data: &[[f32; 4]]) {
        self.color_data = in_array_data.to_vec();
    }

    /// Return the color array.
    pub fn get_array_reference(&self) -> &[[f32; 4]] {
        &self.color_data
    }
}

/// Quaternion array data interface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraDataInterfaceArrayQuat {
    pub internal_quat_data: Vec<[f32; 4]>,
}

impl UNiagaraDataInterfaceArrayQuat {
    /// Create an empty quaternion array.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the quaternion array contents.
    pub fn set_variant_array_data(&mut self, in_array_data: &[[f32; 4]]) {
        self.internal_quat_data = in_array_data.to_vec();
    }

    /// Return the quaternion array.
    pub fn get_array_reference(&self) -> &[[f32; 4]] {
        &self.internal_quat_data
    }
}

/// Matrix array data interface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraDataInterfaceArrayMatrix {
    pub internal_matrix_data: Vec<[[f32; 4]; 4]>,
}

impl UNiagaraDataInterfaceArrayMatrix {
    /// Create an empty matrix array.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the matrix array contents.
    pub fn set_variant_array_data(&mut self, in_array_data: &[[[f32; 4]; 4]]) {
        self.internal_matrix_data = in_array_data.to_vec();
    }

    /// Return the matrix array.
    pub fn get_array_reference(&self) -> &[[[f32; 4]; 4]] {
        &self.internal_matrix_data
    }
}
