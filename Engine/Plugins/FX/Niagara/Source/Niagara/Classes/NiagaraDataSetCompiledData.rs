/// Simulation target for a Niagara data set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSimTarget {
    #[default]
    CPUSim,
    GPUComputeSim,
}

/// Unique identifier for a Niagara data set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDataSetID {
    pub name: String,
}

/// Component counts for one Niagara variable type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraTypeLayoutInfo {
    pub float_components: u32,
    pub int32_components: u32,
    pub half_components: u32,
}

impl FNiagaraTypeLayoutInfo {
    /// Return the number of float components in this type.
    pub fn get_num_float_components(&self) -> u32 {
        self.float_components
    }

    /// Return the number of int32 components in this type.
    pub fn get_num_int32_components(&self) -> u32 {
        self.int32_components
    }

    /// Return the number of half components in this type.
    pub fn get_num_half_components(&self) -> u32 {
        self.half_components
    }
}

/// Layout of one variable inside a data set buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraVariableLayoutInfo {
    float_component_start: u16,
    int32_component_start: u16,
    half_component_start: u16,
    pub layout_info: FNiagaraTypeLayoutInfo,
}

impl FNiagaraVariableLayoutInfo {
    /// Return the first float component index.
    pub fn get_float_component_start(&self) -> u32 {
        u32::from(self.float_component_start)
    }

    /// Return the first int32 component index.
    pub fn get_int32_component_start(&self) -> u32 {
        u32::from(self.int32_component_start)
    }

    /// Return the first half component index.
    pub fn get_half_component_start(&self) -> u32 {
        u32::from(self.half_component_start)
    }

    /// Set the first float component index.
    pub fn set_float_component_start(&mut self, offset: u32) -> Result<(), String> {
        self.float_component_start = u16::try_from(offset)
            .map_err(|_| format!("Float component offset {offset} is too large"))?;
        Ok(())
    }

    /// Set the first int32 component index.
    pub fn set_int32_component_start(&mut self, offset: u32) -> Result<(), String> {
        self.int32_component_start = u16::try_from(offset)
            .map_err(|_| format!("Int32 component offset {offset} is too large"))?;
        Ok(())
    }

    /// Set the first half component index.
    pub fn set_half_component_start(&mut self, offset: u32) -> Result<(), String> {
        self.half_component_start = u16::try_from(offset)
            .map_err(|_| format!("Half component offset {offset} is too large"))?;
        Ok(())
    }

    /// Return the float component count of this variable.
    pub fn get_num_float_components(&self) -> u32 {
        self.layout_info.float_components
    }

    /// Return the int32 component count of this variable.
    pub fn get_num_int32_components(&self) -> u32 {
        self.layout_info.int32_components
    }

    /// Return the half component count of this variable.
    pub fn get_num_half_components(&self) -> u32 {
        self.layout_info.half_components
    }
}

/// Variable definition used to build a data set layout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraVariableBase {
    pub name: String,
    pub type_name: String,
    pub layout_info: FNiagaraTypeLayoutInfo,
}

impl FNiagaraVariableBase {
    /// Return whether this variable uses 16-bit half-float storage.
    pub fn is_half_type(&self) -> bool {
        self.layout_info.half_components > 0 || self.type_name.contains("Half")
    }
}

/// Complete layout and target description for one Niagara data set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDataSetCompiledData {
    pub variables: Vec<FNiagaraVariableBase>,
    pub variable_layouts: Vec<FNiagaraVariableLayoutInfo>,
    pub id: FNiagaraDataSetID,
    pub total_float_components: u32,
    pub total_int32_components: u32,
    pub total_half_components: u32,
    pub requires_persistent_ids: bool,
    pub sim_target: ENiagaraSimTarget,
}

impl FNiagaraDataSetCompiledData {
    /// Create an empty data set layout.
    pub fn new() -> Self {
        Self::default()
    }

    /// Clear all variables and layout data.
    pub fn empty(&mut self) {
        self.variables.clear();
        self.variable_layouts.clear();
        self.total_float_components = 0;
        self.total_int32_components = 0;
        self.total_half_components = 0;
    }

    /// Rebuild variable layout offsets and total component counts.
    pub fn build_layout(&mut self) {
        self.variable_layouts.clear();
        self.total_float_components = 0;
        self.total_int32_components = 0;
        self.total_half_components = 0;
        for variable in &self.variables {
            let mut layout = FNiagaraVariableLayoutInfo {
                layout_info: variable.layout_info,
                ..FNiagaraVariableLayoutInfo::default()
            };
            let _ = layout.set_float_component_start(self.total_float_components);
            let _ = layout.set_int32_component_start(self.total_int32_components);
            let _ = layout.set_half_component_start(self.total_half_components);
            self.total_float_components += layout.get_num_float_components();
            self.total_int32_components += layout.get_num_int32_components();
            self.total_half_components += layout.get_num_half_components();
            self.variable_layouts.push(layout);
        }
    }

    /// Find a variable layout by variable name and type name.
    pub fn find_variable_layout_info(
        &self,
        variable: &FNiagaraVariableBase,
    ) -> Option<&FNiagaraVariableLayoutInfo> {
        self.variables
            .iter()
            .position(|candidate| {
                candidate.name == variable.name && candidate.type_name == variable.type_name
            })
            .and_then(|index| self.variable_layouts.get(index))
    }
}
