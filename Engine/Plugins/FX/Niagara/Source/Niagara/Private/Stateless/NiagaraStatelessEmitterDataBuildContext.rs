use crate::compiled_data::FNiagaraVariableBase;

/// Minimum static buffer size in bytes matching `MinSafeBufferSize = 16`.
pub const STATELESS_MIN_SAFE_BUFFER_SIZE: usize = 16;
/// Deduplication alignment block size in bytes matching `BlockSize = 4`.
pub const STATELESS_STATIC_DATA_BLOCK_SIZE: usize = 4;

/// Target vector type for `AddRendererBindingOrPromote`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EStatelessPromoteTarget {
    Vec2,
    Vec3,
    Vec4,
    Color,
}

/// Recorded float-to-vector promotion expression matching `FNiagaraStatelessExpression*FromFloatBinding`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FStatelessBuiltExpression {
    pub output_offset_bytes: usize,
    pub expression_name: String,
    pub source_binding_name: String,
    pub target_type: EStatelessPromoteTarget,
}

/// Bound renderer parameter stored in `EmitterData.RendererBindings`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FStatelessRendererBindingEntry {
    pub variable: FNiagaraVariableBase,
    pub offset_bytes: usize,
    pub default_value: Vec<u8>,
}

/// Registered module simulation callback metadata matching `SimulateFunctions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FStatelessSimulateEntry {
    pub module_id: u32,
    pub built_data_offset: usize,
    pub shader_parameter_offset: i32,
    pub random_seed_offset: i32,
}

/// Emitter data accumulator populated by `FNiagaraStatelessEmitterDataBuildContext`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraStatelessBuiltEmitterData {
    pub particle_variables: Vec<FNiagaraVariableBase>,
    pub static_data_buffer_cpu: Vec<u8>,
    pub built_data: Vec<u8>,
    pub shared_built_data: Vec<u8>,
    pub shared_built_data_offsets: Vec<(String, usize)>,
    pub renderer_bindings: Vec<FStatelessRendererBindingEntry>,
    pub renderer_binding_bytes: usize,
    pub expressions: Vec<FStatelessBuiltExpression>,
    pub simulate_functions: Vec<FStatelessSimulateEntry>,
    pub render_resources_initialized: bool,
}

/// Stateless emitter build context matching UE `FNiagaraStatelessEmitterDataBuildContext`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraStatelessEmitterDataBuildContext {
    pub emitter_data: FNiagaraStatelessBuiltEmitterData,
    pub module_built_data_offset: usize,
    pub shader_parameter_offset: i32,
    pub random_seed_offset: i32,
}

impl FNiagaraStatelessEmitterDataBuildContext {
    /// Construct a build context with compiled particle variables.
    pub fn new(particle_variables: Vec<FNiagaraVariableBase>) -> Self {
        Self {
            emitter_data: FNiagaraStatelessBuiltEmitterData {
                particle_variables,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// Snapshot module offsets and increment random seed offset matching `PreModuleBuild`.
    pub fn pre_module_build(&mut self, shader_parameter_offset: i32) {
        self.module_built_data_offset = self.emitter_data.built_data.len();
        self.shader_parameter_offset = shader_parameter_offset;
        self.random_seed_offset += 1;
    }

    /// Deduplicate 4-byte-aligned static data and return its 4-byte block index (`AddStaticData`).
    pub fn add_static_data_bytes(&mut self, data: &[u8]) -> Result<u32, String> {
        if data.is_empty() {
            return Ok(0);
        }
        if !data.len().is_multiple_of(STATELESS_STATIC_DATA_BLOCK_SIZE) {
            return Err(format!(
                "Static data size {} must be a multiple of {}",
                data.len(),
                STATELESS_STATIC_DATA_BLOCK_SIZE
            ));
        }
        let buf = &mut self.emitter_data.static_data_buffer_cpu;
        let end = buf.len();
        let mut offset = 0usize;
        while offset + data.len() <= end {
            if &buf[offset..offset + data.len()] == data {
                return Ok((offset / STATELESS_STATIC_DATA_BLOCK_SIZE) as u32);
            }
            offset += STATELESS_STATIC_DATA_BLOCK_SIZE;
        }
        let out_index = buf.len();
        buf.extend_from_slice(data);
        Ok((out_index / STATELESS_STATIC_DATA_BLOCK_SIZE) as u32)
    }

    /// Deduplicate `f32` slice in static data buffer matching `AddStaticData(TConstArrayView<float>)`.
    pub fn add_static_data_f32(&mut self, values: &[f32]) -> Result<u32, String> {
        let mut bytes = Vec::with_capacity(values.len() * 4);
        for &v in values {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        self.add_static_data_bytes(&bytes)
    }

    /// Allocate aligned zeroed bytes in `built_data` and return byte offset (`AllocateBuiltData`).
    pub fn allocate_built_data(&mut self, size: usize, alignment: usize) -> usize {
        let aligned = align_up(self.emitter_data.built_data.len(), alignment.max(1));
        self.emitter_data.built_data.resize(aligned + size, 0);
        aligned
    }

    /// Allocate unique named aligned bytes in `shared_built_data` (`AllocateSharedBuiltData`).
    pub fn allocate_shared_built_data(
        &mut self,
        data_name: &str,
        size: usize,
        alignment: usize,
    ) -> Result<usize, String> {
        if self
            .emitter_data
            .shared_built_data_offsets
            .iter()
            .any(|(name, _)| name == data_name)
        {
            return Err(format!("Duplicate shared built data name '{data_name}'"));
        }
        let aligned = align_up(self.emitter_data.shared_built_data.len(), alignment.max(1));
        self.emitter_data
            .shared_built_data
            .resize(aligned + size, 0);
        self.emitter_data
            .shared_built_data_offsets
            .push((data_name.to_string(), aligned));
        Ok(aligned)
    }

    /// Add a renderer binding and return its `u32` word offset (`AddRendererBinding`).
    pub fn add_renderer_binding(
        &mut self,
        variable: &FNiagaraVariableBase,
        default_value: &[u8],
    ) -> i32 {
        if variable.name.is_empty() {
            return -1;
        }
        if let Some(existing) = self
            .emitter_data
            .renderer_bindings
            .iter()
            .find(|b| b.variable == *variable)
        {
            return (existing.offset_bytes / 4) as i32;
        }
        let byte_size = variable_byte_size(&variable.type_name).max(default_value.len());
        let offset_bytes = align_up(self.emitter_data.renderer_binding_bytes, 4);
        self.emitter_data.renderer_binding_bytes = offset_bytes + align_up(byte_size, 4);
        self.emitter_data
            .renderer_bindings
            .push(FStatelessRendererBindingEntry {
                variable: variable.clone(),
                offset_bytes,
                default_value: default_value.to_vec(),
            });
        (offset_bytes / 4) as i32
    }

    /// Bind directly or promote a `Float` binding via a stateless expression (`AddRendererBindingOrPromote`).
    pub fn add_renderer_binding_or_promote(
        &mut self,
        binding: &FNiagaraVariableBase,
        target: EStatelessPromoteTarget,
    ) -> i32 {
        if binding.type_name == "Float" {
            let expr_idx = self.emitter_data.expressions.len();
            let expr_name = format!("__StatelessInternal__.Expression_{expr_idx}");
            let out_type = match target {
                EStatelessPromoteTarget::Vec2 => "Vec2",
                EStatelessPromoteTarget::Vec3 => "Vec3",
                EStatelessPromoteTarget::Vec4 => "Vec4",
                EStatelessPromoteTarget::Color => "Color",
            };
            let expr_var = FNiagaraVariableBase {
                name: expr_name.clone(),
                type_name: out_type.to_string(),
                ..Default::default()
            };
            let word_offset = self.add_renderer_binding(&expr_var, &[]);
            self.emitter_data
                .expressions
                .push(FStatelessBuiltExpression {
                    output_offset_bytes: (word_offset as usize) * 4,
                    expression_name: expr_name,
                    source_binding_name: binding.name.clone(),
                    target_type: target,
                });
            word_offset
        } else {
            self.add_renderer_binding(binding, &[])
        }
    }

    /// Record a module simulation entry matching `AddParticleSimulationExecSimulate`.
    pub fn add_particle_simulation_exec_simulate(&mut self, module_id: u32) {
        self.emitter_data
            .simulate_functions
            .push(FStatelessSimulateEntry {
                module_id,
                built_data_offset: self.module_built_data_offset,
                shader_parameter_offset: self.shader_parameter_offset,
                random_seed_offset: self.random_seed_offset,
            });
    }

    /// Locate a particle variable index matching `FindParticleVariableIndex`.
    pub fn find_particle_variable_index(&self, variable: &FNiagaraVariableBase) -> i32 {
        self.emitter_data
            .particle_variables
            .iter()
            .position(|v| v == variable)
            .map_or(-1, |idx| idx as i32)
    }

    /// Pad `static_data_buffer_cpu` to `MinSafeBufferSize` and finalize matching destructor.
    pub fn finalize(mut self) -> FNiagaraStatelessBuiltEmitterData {
        if self.emitter_data.static_data_buffer_cpu.len() < STATELESS_MIN_SAFE_BUFFER_SIZE {
            self.emitter_data
                .static_data_buffer_cpu
                .resize(STATELESS_MIN_SAFE_BUFFER_SIZE, 0);
        }
        self.emitter_data.render_resources_initialized = true;
        self.emitter_data
    }
}

/// Align `offset` up to `alignment`.
fn align_up(offset: usize, alignment: usize) -> usize {
    let rem = offset % alignment;
    if rem == 0 {
        offset
    } else {
        offset + (alignment - rem)
    }
}

/// Return byte size for common Niagara binding types.
fn variable_byte_size(type_name: &str) -> usize {
    match type_name {
        "Vec2" => 8,
        "Vec3" | "Position" => 12,
        "Vec4" | "Color" | "Quat" => 16,
        _ => 4,
    }
}
