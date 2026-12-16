use crate::compiled_data::{FNiagaraDataSetCompiledData, FNiagaraVariableBase};

/// Packed variable component layout entry matching `FParticleSimulationExecData::FVariableComponentOffset`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FStatelessVariableComponentOffset {
    pub component_type: u8,
    pub offset: u32,
    pub num: u32,
}

/// Required component offset entry matching `FParticleSimulationExecData::FRequiredComponentOffset`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FStatelessRequiredComponentOffset {
    pub is_transient: bool,
    pub offset: u32,
}

/// CPU stateless particle execution layout matching UE `NiagaraStateless::FParticleSimulationExecData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FStatelessParticleSimulationExecData {
    pub variable_component_offsets: Vec<FStatelessVariableComponentOffset>,
    pub required_component_offsets: Vec<FStatelessRequiredComponentOffset>,
    pub required_component_byte_size: u32,
}

impl FStatelessParticleSimulationExecData {
    /// Build variable and required component offset tables from `compiled_data` and `required_components`.
    pub fn build(
        compiled_data: &FNiagaraDataSetCompiledData,
        required_components: &[FNiagaraVariableBase],
    ) -> Result<Self, String> {
        let num_variables = compiled_data
            .variables
            .len()
            .min(compiled_data.variable_layouts.len());
        let mut variable_component_offsets =
            vec![FStatelessVariableComponentOffset::default(); num_variables];
        for (slot, layout) in variable_component_offsets
            .iter_mut()
            .zip(compiled_data.variable_layouts.iter().take(num_variables))
        {
            if layout.get_num_float_components() > 0 {
                if layout.get_num_int32_components() != 0 || layout.get_num_half_components() != 0 {
                    return Err("Stateless variable cannot mix float with int32/half".to_string());
                }
                slot.component_type = 0;
                slot.offset = layout.get_float_component_start();
                slot.num = layout.get_num_float_components();
            } else if layout.get_num_int32_components() > 0 {
                if layout.get_num_float_components() != 0 || layout.get_num_half_components() != 0 {
                    return Err("Stateless variable cannot mix int32 with float/half".to_string());
                }
                slot.component_type = 1;
                slot.offset = layout.get_int32_component_start();
                slot.num = layout.get_num_int32_components();
            } else {
                return Err(
                    "Stateless particle simulation does not support half-only variables"
                        .to_string(),
                );
            }
        }

        let mut required_component_offsets = Vec::with_capacity(required_components.len());
        let mut required_component_byte_size = 0u32;
        for req in required_components {
            let output_index = if !req.name.is_empty() && !req.type_name.is_empty() {
                compiled_data
                    .variables
                    .iter()
                    .position(|v| v.name == req.name && v.type_name == req.type_name)
            } else {
                None
            };
            if let Some(idx) = output_index {
                required_component_offsets.push(FStatelessRequiredComponentOffset {
                    is_transient: false,
                    offset: idx as u32,
                });
            } else {
                required_component_offsets.push(FStatelessRequiredComponentOffset {
                    is_transient: true,
                    offset: required_component_byte_size,
                });
                required_component_byte_size += std::mem::size_of::<f32>() as u32;
            }
        }

        Ok(Self {
            variable_component_offsets,
            required_component_offsets,
            required_component_byte_size,
        })
    }
}
