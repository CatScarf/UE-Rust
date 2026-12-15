use crate::vector_vm::FVectorVMExternalFunctionContext;

/// CPU bounds snapshot used by the system properties data interface.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNDISystemPropertiesInstanceData {
    pub bounds: Option<([f32; 3], [f32; 3])>,
    pub fixed_bounds: Option<([f32; 3], [f32; 3])>,
}

impl FNDISystemPropertiesInstanceData {
    /// Create an instance with no valid bounds.
    pub fn new() -> Self {
        Self::default()
    }

    /// Store the current local-space system bounds.
    pub fn set_bounds(&mut self, valid: bool, min: [f32; 3], max: [f32; 3]) {
        self.bounds = valid.then_some((min, max));
    }

    /// Return the current local-space system bounds when valid.
    pub fn get_bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        self.bounds
    }

    /// Store the runtime fixed system bounds.
    pub fn set_fixed_bounds(&mut self, valid: bool, min: [f32; 3], max: [f32; 3]) {
        self.fixed_bounds = valid.then_some((min, max));
    }

    /// Return the runtime fixed system bounds when valid.
    pub fn get_fixed_bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        self.fixed_bounds
    }
}

/// Data interface exposing system bounds to Niagara scripts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDataInterfaceSystemProperties;

impl FNiagaraDataInterfaceSystemProperties {
    /// Create a system properties data interface.
    pub fn new() -> Self {
        Self
    }

    /// Execute the GetSystemBounds VM function over the instance registers.
    pub fn get_bounds(
        &self,
        instance_data: &FNDISystemPropertiesInstanceData,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let out_valid = context.get_next_register();
        let out_min = [
            context.get_next_register(),
            context.get_next_register(),
            context.get_next_register(),
        ];
        let out_max = [
            context.get_next_register(),
            context.get_next_register(),
            context.get_next_register(),
        ];
        for instance_index in 0..context.get_num_instances() {
            if let Some((min, max)) = instance_data.bounds {
                out_valid.set_u32(instance_index, 1);
                for (axis, register) in out_min.iter().enumerate() {
                    register.set_f32(instance_index, min[axis]);
                }
                for (axis, register) in out_max.iter().enumerate() {
                    register.set_f32(instance_index, max[axis]);
                }
            } else {
                out_valid.set_u32(instance_index, 0);
                for register in out_min.iter().chain(out_max.iter()) {
                    register.set_f32(instance_index, 0.0);
                }
            }
        }
    }

    /// Execute the GetSystemFixedBounds VM function over the instance registers.
    pub fn get_fixed_bounds(
        &self,
        instance_data: &FNDISystemPropertiesInstanceData,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let out_valid = context.get_next_register();
        let out_min = [
            context.get_next_register(),
            context.get_next_register(),
            context.get_next_register(),
        ];
        let out_max = [
            context.get_next_register(),
            context.get_next_register(),
            context.get_next_register(),
        ];
        for instance_index in 0..context.get_num_instances() {
            if let Some((min, max)) = instance_data.fixed_bounds {
                out_valid.set_u32(instance_index, 1);
                for (axis, register) in out_min.iter().enumerate() {
                    register.set_f32(instance_index, min[axis]);
                }
                for (axis, register) in out_max.iter().enumerate() {
                    register.set_f32(instance_index, max[axis]);
                }
            } else {
                out_valid.set_u32(instance_index, 0);
                for register in out_min.iter().chain(out_max.iter()) {
                    register.set_f32(instance_index, 0.0);
                }
            }
        }
    }

    /// Execute the SetSystemFixedBounds VM function over the instance registers.
    pub fn set_fixed_bounds(
        &self,
        instance_data: &mut FNDISystemPropertiesInstanceData,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let execute = context.get_next_register();
        let in_valid = context.get_next_register();
        let in_min = [
            context.get_next_register(),
            context.get_next_register(),
            context.get_next_register(),
        ];
        let in_max = [
            context.get_next_register(),
            context.get_next_register(),
            context.get_next_register(),
        ];
        for instance_index in 0..context.get_num_instances() {
            if execute.get_u32(instance_index) == 0 {
                continue;
            }
            let valid = in_valid.get_u32(instance_index) != 0;
            let min = [
                in_min[0].get_f32(instance_index),
                in_min[1].get_f32(instance_index),
                in_min[2].get_f32(instance_index),
            ];
            let max = [
                in_max[0].get_f32(instance_index),
                in_max[1].get_f32(instance_index),
                in_max[2].get_f32(instance_index),
            ];
            instance_data.set_fixed_bounds(valid, min, max);
        }
    }
}
