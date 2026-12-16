/// Lightweight script data-interface binding instance descriptor (`NiagaraDataInterfaceBindingInstance`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDataInterfaceBindingInstance {
    pub script_name: String,
    pub data_interface_name: String,
    pub binding_index: i32,
}

impl FNiagaraDataInterfaceBindingInstance {
    /// Construct a binding instance linking `script_name` to `data_interface_name` at `binding_index`.
    pub fn new(
        script_name: impl Into<String>,
        data_interface_name: impl Into<String>,
        binding_index: i32,
    ) -> Self {
        Self {
            script_name: script_name.into(),
            data_interface_name: data_interface_name.into(),
            binding_index,
        }
    }

    /// Return true when binding index is non-negative and both names are populated.
    pub fn is_valid(&self) -> bool {
        self.binding_index >= 0
            && !self.script_name.is_empty()
            && !self.data_interface_name.is_empty()
    }
}
