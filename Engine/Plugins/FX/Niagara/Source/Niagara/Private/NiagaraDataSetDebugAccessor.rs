use crate::compiled_data::{FNiagaraDataSetCompiledData, FNiagaraVariableBase};
use crate::dataset::FNiagaraDataBuffer;

/// Debug accessor for reading and validating particle attributes matching `FNiagaraDataSetDebugAccessor`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDataSetDebugAccessor {
    pub variable_name: String,
    pub niagara_type_name: String,
    pub is_enum: bool,
    pub is_bool: bool,
    pub num_components_int32: u32,
    pub num_components_float: u32,
    pub num_components_half: u32,
    pub component_index_int32: Option<u32>,
    pub component_index_float: Option<u32>,
    pub component_index_half: Option<u32>,
}

impl FNiagaraDataSetDebugAccessor {
    /// Bind accessor to a named variable inside `compiled_data` matching `Init`.
    pub fn init(
        &mut self,
        compiled_data: &FNiagaraDataSetCompiledData,
        in_variable_name: &str,
    ) -> bool {
        self.variable_name = in_variable_name.to_string();
        self.niagara_type_name.clear();
        self.is_enum = false;
        self.is_bool = false;
        self.num_components_int32 = 0;
        self.num_components_float = 0;
        self.num_components_half = 0;
        self.component_index_int32 = None;
        self.component_index_float = None;
        self.component_index_half = None;

        for (variable, layout) in compiled_data
            .variables
            .iter()
            .zip(compiled_data.variable_layouts.iter())
        {
            if variable.name != in_variable_name {
                continue;
            }
            self.num_components_int32 = layout.get_num_int32_components();
            self.num_components_float = layout.get_num_float_components();
            self.num_components_half = layout.get_num_half_components();
            if self.num_components_int32 > 0 {
                self.component_index_int32 = Some(layout.get_int32_component_start());
            }
            if self.num_components_float > 0 {
                self.component_index_float = Some(layout.get_float_component_start());
            }
            if self.num_components_half > 0 {
                self.component_index_half = Some(layout.get_half_component_start());
            }
            self.niagara_type_name = variable.type_name.clone();
            self.is_bool = variable.type_name == "NiagaraBool" || variable.type_name == "bool";
            self.is_enum = variable.type_name.starts_with("Enum:")
                || variable.type_name.starts_with("ENiagara");
            return self.num_components_int32
                + self.num_components_float
                + self.num_components_half
                > 0;
        }
        false
    }

    /// Read one 32-bit float component matching `ReadFloat`.
    pub fn read_float(
        &self,
        data_buffer: &FNiagaraDataBuffer,
        instance: u32,
        component: u32,
    ) -> f32 {
        let Some(base_idx) = self.component_index_float else {
            return 0.0;
        };
        if instance >= data_buffer.get_num_instances() || component >= self.num_components_float {
            return 0.0;
        }
        data_buffer
            .get_float_component((base_idx + component) as usize)
            .and_then(|slice| slice.get(instance as usize))
            .map(|&bits| f32::from_bits(bits))
            .unwrap_or(0.0)
    }

    /// Read one IEEE 754 binary16 half-float component as `f32` matching `ReadHalf`.
    pub fn read_half(
        &self,
        data_buffer: &FNiagaraDataBuffer,
        instance: u32,
        component: u32,
    ) -> f32 {
        let Some(base_idx) = self.component_index_half else {
            return 0.0;
        };
        if instance >= data_buffer.get_num_instances() || component >= self.num_components_half {
            return 0.0;
        }
        data_buffer
            .get_half_component((base_idx + component) as usize)
            .and_then(|slice| slice.get(instance as usize))
            .map(|&bits| half_bits_to_f32((bits & 0xFFFF) as u16))
            .unwrap_or(0.0)
    }

    /// Read one 32-bit signed integer component matching `ReadInt`.
    pub fn read_int(&self, data_buffer: &FNiagaraDataBuffer, instance: u32, component: u32) -> i32 {
        let Some(base_idx) = self.component_index_int32 else {
            return 0;
        };
        if instance >= data_buffer.get_num_instances() || component >= self.num_components_int32 {
            return 0;
        }
        data_buffer
            .get_int32_component((base_idx + component) as usize)
            .and_then(|slice| slice.get(instance as usize))
            .map(|&bits| bits as i32)
            .unwrap_or(0)
    }

    /// Validate all float/half components of a single instance for finiteness (`ValidateDataBuffer`).
    pub fn validate_data_buffer_instance<F>(
        compiled_data: &FNiagaraDataSetCompiledData,
        data_buffer: &FNiagaraDataBuffer,
        instance: u32,
        mut error_callback: F,
    ) -> bool
    where
        F: FnMut(&FNiagaraVariableBase, i32),
    {
        if instance >= data_buffer.get_num_instances() {
            return true;
        }
        let mut is_valid = true;
        for (variable, layout) in compiled_data
            .variables
            .iter()
            .zip(compiled_data.variable_layouts.iter())
        {
            if layout.get_num_float_components() > 0 {
                let start = layout.get_float_component_start();
                for c in 0..layout.get_num_float_components() {
                    if let Some(&bits) = data_buffer
                        .get_float_component((start + c) as usize)
                        .and_then(|s| s.get(instance as usize))
                        && !f32::from_bits(bits).is_finite()
                    {
                        is_valid = false;
                        error_callback(variable, c as i32);
                    }
                }
            } else if layout.get_num_half_components() > 0 {
                let start = layout.get_half_component_start();
                for c in 0..layout.get_num_half_components() {
                    if let Some(&bits) = data_buffer
                        .get_half_component((start + c) as usize)
                        .and_then(|s| s.get(instance as usize))
                        && !half_bits_to_f32((bits & 0xFFFF) as u16).is_finite()
                    {
                        is_valid = false;
                        error_callback(variable, c as i32);
                    }
                }
            }
        }
        is_valid
    }

    /// Validate all float/half components across all instances (`ValidateDataBuffer`).
    pub fn validate_data_buffer_all<F>(
        compiled_data: &FNiagaraDataSetCompiledData,
        data_buffer: &FNiagaraDataBuffer,
        mut error_callback: F,
    ) -> bool
    where
        F: FnMut(&FNiagaraVariableBase, u32, i32),
    {
        let mut is_valid = true;
        let num_instances = data_buffer.get_num_instances();
        for (variable, layout) in compiled_data
            .variables
            .iter()
            .zip(compiled_data.variable_layouts.iter())
        {
            if layout.get_num_float_components() > 0 {
                let start = layout.get_float_component_start();
                for c in 0..layout.get_num_float_components() {
                    if let Some(slice) = data_buffer.get_float_component((start + c) as usize) {
                        for (inst, &bits) in slice.iter().take(num_instances as usize).enumerate() {
                            if !f32::from_bits(bits).is_finite() {
                                is_valid = false;
                                error_callback(variable, inst as u32, c as i32);
                            }
                        }
                    }
                }
            } else if layout.get_num_half_components() > 0 {
                let start = layout.get_half_component_start();
                for c in 0..layout.get_num_half_components() {
                    if let Some(slice) = data_buffer.get_half_component((start + c) as usize) {
                        for (inst, &bits) in slice.iter().take(num_instances as usize).enumerate() {
                            if !half_bits_to_f32((bits & 0xFFFF) as u16).is_finite() {
                                is_valid = false;
                                error_callback(variable, inst as u32, c as i32);
                            }
                        }
                    }
                }
            }
        }
        is_valid
    }
}

/// Convert IEEE 754 binary16 bit pattern to `f32`.
pub fn half_bits_to_f32(bits: u16) -> f32 {
    let sign = u32::from((bits >> 15) & 1) << 31;
    let exp = u32::from((bits >> 10) & 0x1F);
    let frac = u32::from(bits & 0x03FF);
    let f32_bits = if exp == 0 {
        if frac == 0 {
            sign
        } else {
            let mut m = frac;
            let mut e = 127 - 14;
            while (m & 0x0400) == 0 {
                m <<= 1;
                e -= 1;
            }
            sign | (e << 23) | ((m & 0x03FF) << 13)
        }
    } else if exp == 0x1F {
        sign | (0xFF << 23) | (frac << 13)
    } else {
        sign | ((exp + 127 - 15) << 23) | (frac << 13)
    };
    f32::from_bits(f32_bits)
}
