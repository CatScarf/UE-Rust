/// Int32 array data interface.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceArrayInt32 {
    pub int_data: Vec<i32>,
}

impl UNiagaraDataInterfaceArrayInt32 {
    /// Create an empty int32 array.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the int32 array contents.
    pub fn set_variant_array_data(&mut self, in_array_data: &[i32]) {
        self.int_data = in_array_data.to_vec();
    }

    /// Set one value and optionally grow the array to fit.
    pub fn set_variant_array_value(&mut self, index: usize, value: i32, b_size_to_fit: bool) {
        if index >= self.int_data.len() {
            if !b_size_to_fit {
                return;
            }
            self.int_data.resize(index + 1, 0);
        }
        self.int_data[index] = value;
    }

    /// Return the int32 array.
    pub fn get_array_reference(&self) -> &[i32] {
        &self.int_data
    }

    /// Return the mutable int32 array.
    pub fn get_array_reference_mut(&mut self) -> &mut Vec<i32> {
        &mut self.int_data
    }
}

/// UInt8 array data interface.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceArrayUInt8 {
    pub internal_int_data: Vec<u8>,
}

impl UNiagaraDataInterfaceArrayUInt8 {
    /// Create an empty uint8 array.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the uint8 array contents.
    pub fn set_variant_array_data(&mut self, in_array_data: &[u8]) {
        self.internal_int_data = in_array_data.to_vec();
    }

    /// Return the uint8 array.
    pub fn get_array_reference(&self) -> &[u8] {
        &self.internal_int_data
    }

    /// Return the mutable uint8 array.
    pub fn get_array_reference_mut(&mut self) -> &mut Vec<u8> {
        &mut self.internal_int_data
    }
}

/// Boolean array data interface.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceArrayBool {
    pub bool_data: Vec<bool>,
}

impl UNiagaraDataInterfaceArrayBool {
    /// Create an empty boolean array.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the boolean array contents.
    pub fn set_variant_array_data(&mut self, in_array_data: &[bool]) {
        self.bool_data = in_array_data.to_vec();
    }

    /// Return the boolean array.
    pub fn get_array_reference(&self) -> &[bool] {
        &self.bool_data
    }

    /// Return the mutable boolean array.
    pub fn get_array_reference_mut(&mut self) -> &mut Vec<bool> {
        &mut self.bool_data
    }
}
