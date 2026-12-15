use crate::simplex_noise::{jacobian_simplex_alu, simplex_noise_offset_from_seed};
use crate::vector_vm::FVectorVMExternalFunctionContext;

/// Render-thread offset data for the curl noise proxy.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraDataInterfaceProxyCurlNoise {
    pub offset_from_seed: [f32; 3],
}

impl FNiagaraDataInterfaceProxyCurlNoise {
    /// Return the cached seed offset.
    pub fn get_offset_from_seed(&self) -> [f32; 3] {
        self.offset_from_seed
    }
}

/// CPU-side curl noise data interface settings.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraDataInterfaceCurlNoise {
    pub seed: u32,
    pub offset_from_seed: [f32; 3],
}

impl Default for FNiagaraDataInterfaceCurlNoise {
    /// Create a curl noise interface with seed zero.
    fn default() -> Self {
        Self::new()
    }
}

impl FNiagaraDataInterfaceCurlNoise {
    /// Create the interface and precompute its seed offset.
    pub fn new() -> Self {
        Self {
            seed: 0,
            offset_from_seed: simplex_noise_offset_from_seed(0),
        }
    }

    /// Recompute the cached offset after construction.
    pub fn post_init_properties(&mut self) {
        self.offset_from_seed = simplex_noise_offset_from_seed(self.seed);
    }

    /// Recompute the cached offset after loading.
    pub fn post_load(&mut self) {
        self.offset_from_seed = simplex_noise_offset_from_seed(self.seed);
    }

    /// Set the seed and recompute the cached offset.
    pub fn set_seed(&mut self, seed: u32) {
        self.seed = seed;
        self.offset_from_seed = simplex_noise_offset_from_seed(seed);
    }

    /// Copy seed and cached offset into another interface.
    pub fn copy_to(&self, destination: &mut Self) {
        destination.seed = self.seed;
        destination.offset_from_seed = self.offset_from_seed;
    }

    /// Return whether two curl noise interfaces have the same seed.
    pub fn equals(&self, other: &Self) -> bool {
        self.seed == other.seed
    }

    /// Sample the curl of the seeded simplex field at one position.
    pub fn sample_field(&self, coords: [f32; 3]) -> [f32; 3] {
        let shifted = [
            coords[0] + self.offset_from_seed[0],
            coords[1] + self.offset_from_seed[1],
            coords[2] + self.offset_from_seed[2],
        ];
        let jacobian = jacobian_simplex_alu(shifted);
        [
            jacobian.element(1, 2) - jacobian.element(2, 1),
            jacobian.element(2, 0) - jacobian.element(0, 2),
            jacobian.element(0, 1) - jacobian.element(1, 0),
        ]
    }

    /// Execute SampleNoiseField over the VM external function registers.
    pub fn sample_noise_field(&self, context: &mut FVectorVMExternalFunctionContext) {
        let x_param = context.get_next_register();
        let y_param = context.get_next_register();
        let z_param = context.get_next_register();
        let out_x = context.get_next_register();
        let out_y = context.get_next_register();
        let out_z = context.get_next_register();
        let num_instances = context.get_num_instances();
        for instance in 0..num_instances {
            let coords = [
                x_param.get_f32(instance),
                y_param.get_f32(instance),
                z_param.get_f32(instance),
            ];
            let value = self.sample_field(coords);
            out_x.set_f32(instance, value[0]);
            out_y.set_f32(instance, value[1]);
            out_z.set_f32(instance, value[2]);
        }
    }

    /// Build the render-thread proxy state for this interface.
    pub fn create_proxy(&self) -> FNiagaraDataInterfaceProxyCurlNoise {
        FNiagaraDataInterfaceProxyCurlNoise {
            offset_from_seed: self.offset_from_seed,
        }
    }
}
