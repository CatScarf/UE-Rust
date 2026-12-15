/// Persistent particle identifier value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraID {
    pub index: i32,
    pub acquire_tag: i32,
}

/// Niagara persistent ID array data interface.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceArrayNiagaraID {
    pub int_data: Vec<FNiagaraID>,
}

impl UNiagaraDataInterfaceArrayNiagaraID {
    /// Create an empty ID array.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the ID array contents.
    pub fn set_variant_array_data(&mut self, in_array_data: &[FNiagaraID]) {
        self.int_data = in_array_data.to_vec();
    }

    /// Return the ID array.
    pub fn get_array_reference(&self) -> &[FNiagaraID] {
        &self.int_data
    }

    /// Return the mutable ID array.
    pub fn get_array_reference_mut(&mut self) -> &mut Vec<FNiagaraID> {
        &mut self.int_data
    }
}
