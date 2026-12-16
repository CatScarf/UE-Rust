/// Typed parameter with raw constant bytes stored inside `FNiagaraParameters`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraParameterValue {
    pub name: String,
    pub type_name: String,
    pub data: Vec<u8>,
}

impl FNiagaraParameterValue {
    /// Return true when name and type match (`FNiagaraVariable::operator==`).
    pub fn matches_key(&self, other: &Self) -> bool {
        self.name == other.name && self.type_name == other.type_name
    }
}

/// Legacy parameter list and constants-table packer matching UE `FNiagaraParameters`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraParameters {
    pub parameters: Vec<FNiagaraParameterValue>,
}

impl FNiagaraParameters {
    /// Clear all stored parameters (`Empty`).
    pub fn empty(&mut self) {
        self.parameters.clear();
    }

    /// Format diagnostic dump lines matching `DumpParameters`.
    pub fn dump_parameters(&self) -> Vec<String> {
        self.parameters
            .iter()
            .map(|p| format!("Param: {} Type : {}", p.name, p.type_name))
            .collect()
    }

    /// Pack parameters into a contiguous constants table overriding with `externals` (`AppendToConstantsTable`).
    pub fn append_to_constants_table_with_externals(&self, externals: &Self) -> Vec<u8> {
        let mut out = Vec::new();
        for param in &self.parameters {
            if let Some(ext) = externals.find_parameter(&param.name, &param.type_name) {
                out.extend_from_slice(&ext.data);
            } else {
                out.extend_from_slice(&param.data);
            }
        }
        out
    }

    /// Pack parameters directly into a contiguous constants table (`AppendToConstantsTable`).
    pub fn append_to_constants_table(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for param in &self.parameters {
            out.extend_from_slice(&param.data);
        }
        out
    }

    /// Update an existing parameter or append a new one (`SetOrAdd`).
    pub fn set_or_add(&mut self, in_param: FNiagaraParameterValue) -> usize {
        if let Some(idx) = self
            .parameters
            .iter()
            .position(|p| p.matches_key(&in_param))
        {
            self.parameters[idx] = in_param;
            idx
        } else {
            let idx = self.parameters.len();
            self.parameters.push(in_param);
            idx
        }
    }

    /// Find parameter by `(name, type_name)` matching `FindParameter`.
    pub fn find_parameter(&self, name: &str, type_name: &str) -> Option<&FNiagaraParameterValue> {
        self.parameters
            .iter()
            .find(|p| p.name == name && p.type_name == type_name)
    }

    /// Find mutable parameter by `(name, type_name)` matching `FindParameter`.
    pub fn find_parameter_mut(
        &mut self,
        name: &str,
        type_name: &str,
    ) -> Option<&mut FNiagaraParameterValue> {
        self.parameters
            .iter_mut()
            .find(|p| p.name == name && p.type_name == type_name)
    }
}
