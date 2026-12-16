/// Particle identity pair `(index, acquire_tag)` matching `FNiagaraID`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraArrayIdElement {
    pub index: i32,
    pub acquire_tag: i32,
}

/// Array Data Interface storing `FNiagaraID` elements (`UNiagaraDataInterfaceArrayNiagaraID`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceArrayNiagaraIdImpl {
    pub int_data: Vec<FNiagaraArrayIdElement>,
}

impl UNiagaraDataInterfaceArrayNiagaraIdImpl {
    /// Return array length (`Length`).
    pub fn length(&self) -> usize {
        self.int_data.len()
    }

    /// Fetch element at clamped index matching UE Niagara array indexing (`Get`).
    pub fn get_clamped(&self, index: i32) -> FNiagaraArrayIdElement {
        if self.int_data.is_empty() {
            return FNiagaraArrayIdElement::default();
        }
        let clamped = index.clamp(0, (self.int_data.len() - 1) as i32) as usize;
        self.int_data[clamped]
    }

    /// Resize array filling new slots with default `FNiagaraID` (`Resize`).
    pub fn resize(&mut self, new_len: usize) {
        self.int_data
            .resize(new_len, FNiagaraArrayIdElement::default());
    }
}
