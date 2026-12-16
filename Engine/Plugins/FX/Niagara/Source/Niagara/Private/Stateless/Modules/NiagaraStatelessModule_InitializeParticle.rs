/// Shader template path matching `UNiagaraStatelessModule_InitializeParticle::GetShaderTemplatePath`.
pub const INIT_PARTICLE_SHADER_TEMPLATE_PATH: &str =
    "/Plugin/FX/Niagara/Private/Stateless/Modules/NiagaraStatelessModule_InitializeParticle.ush";

/// Module flag bit for uniform 2D sprite size matching `EInitializeParticleModuleFlag_UniformSpriteSize`.
pub const INIT_PARTICLE_FLAG_UNIFORM_SPRITE_SIZE: u32 = 1 << 0;
/// Module flag bit for uniform 3D mesh scale matching `EInitializeParticleModuleFlag_UniformMeshScale`.
pub const INIT_PARTICLE_FLAG_UNIFORM_MESH_SCALE: u32 = 1 << 1;

/// Variable filter mode matching `UNiagaraStatelessModule::EVariableFilter`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EStatelessVariableFilter {
    None,
    Used,
}

/// Scalar `[min, max]` range matching `FNiagaraStatelessRangeFloat`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FStatelessRangeFloat {
    pub min: f32,
    pub max: f32,
}

impl FStatelessRangeFloat {
    /// Convert range to `(scale, bias)` where `val = rand * scale + bias`.
    pub fn to_scale_bias(self) -> (f32, f32) {
        (self.max - self.min, self.min)
    }
}

/// 2D `[min, max]` range matching `FNiagaraStatelessRangeVector2`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FStatelessRangeVec2 {
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub is_uniform: bool,
}

impl FStatelessRangeVec2 {
    /// Convert range to `(scale, bias)` matching `ConvertRangeToScaleBias`.
    pub fn to_scale_bias(self) -> ([f32; 2], [f32; 2]) {
        (
            [self.max[0] - self.min[0], self.max[1] - self.min[1]],
            self.min,
        )
    }
}

/// 3D `[min, max]` range matching `FNiagaraStatelessRangeVector3`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FStatelessRangeVec3 {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub is_uniform: bool,
}

impl FStatelessRangeVec3 {
    /// Convert range to `(scale, bias)` matching `ConvertRangeToScaleBias`.
    pub fn to_scale_bias(self) -> ([f32; 3], [f32; 3]) {
        (
            [
                self.max[0] - self.min[0],
                self.max[1] - self.min[1],
                self.max[2] - self.min[2],
            ],
            self.min,
        )
    }
}

/// Shared system-scale build data applied in `SetShaderParameters` matching `FNiagaraStatelessSystemScaleBuildData`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraStatelessSystemScaleBuildData {
    pub scale_initial_sprite_size: bool,
    pub scale_initial_sprite_size_by_single_axis: bool,
    pub scale_initial_sprite_size_axis: usize,
    pub scale_initial_sprite_size_scale_amount: f32,
    pub scale_initial_ribbon_width: bool,
    pub scale_initial_ribbon_width_by_single_axis: bool,
    pub scale_initial_ribbon_width_scaling_axis: usize,
    pub scale_initial_ribbon_width_scale_amount: f32,
}

/// Built emitter data matching `NSMInitializeParticlePrivate::FModuleBuiltData`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FInitParticleBuiltData {
    pub module_flags: u32,
    pub lifetime_range: FStatelessRangeFloat,
    pub initial_position: [f32; 3],
    pub initial_color: [f32; 4],
    pub mass_range: FStatelessRangeFloat,
    pub sprite_size_range: FStatelessRangeVec2,
    pub sprite_rotation_range: FStatelessRangeFloat,
    pub mesh_scale_range: FStatelessRangeVec3,
    pub ribbon_width_range: FStatelessRangeFloat,
}

/// Shader parameters matching `NiagaraStateless::FInitializeParticleModule_ShaderParameters`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FInitializeParticleShaderParameters {
    pub module_flags: u32,
    pub initial_position: [f32; 3],
    pub initial_color: [f32; 4],
    pub sprite_size_scale: [f32; 2],
    pub sprite_size_bias: [f32; 2],
    pub sprite_rotation_scale: f32,
    pub sprite_rotation_bias: f32,
    pub mesh_scale_scale: [f32; 3],
    pub mesh_scale_bias: [f32; 3],
    pub ribbon_width_scale: f32,
    pub ribbon_width_bias: f32,
}

/// Per-particle output state written by `ParticleSimulate`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FStatelessInitParticleState {
    pub unique_id: i32,
    pub position: [f32; 3],
    pub color: [f32; 4],
    pub ribbon_width: f32,
    pub sprite_size: [f32; 2],
    pub sprite_rotation: f32,
    pub scale: [f32; 3],
    pub previous_position: [f32; 3],
    pub previous_ribbon_width: f32,
    pub previous_sprite_size: [f32; 2],
    pub previous_sprite_rotation: f32,
    pub previous_scale: [f32; 3],
}

/// Stateless particle initialization module matching `UNiagaraStatelessModule_InitializeParticle`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UNiagaraStatelessModuleInitializeParticle {
    pub lifetime_distribution: FStatelessRangeFloat,
    pub color_distribution: [f32; 4],
    pub mass_distribution: FStatelessRangeFloat,
    pub sprite_size_distribution: FStatelessRangeVec2,
    pub sprite_rotation_distribution: FStatelessRangeFloat,
    pub mesh_scale_distribution: FStatelessRangeVec3,
    pub write_ribbon_width: bool,
    pub ribbon_width_distribution: FStatelessRangeFloat,
    pub initial_position_distribution: [f32; 3],
}

impl Default for UNiagaraStatelessModuleInitializeParticle {
    /// Construct module with UE 6 `FNiagaraStatelessGlobals` defaults.
    fn default() -> Self {
        Self {
            lifetime_distribution: FStatelessRangeFloat { min: 1.0, max: 1.0 },
            color_distribution: [1.0, 1.0, 1.0, 1.0],
            mass_distribution: FStatelessRangeFloat { min: 1.0, max: 1.0 },
            sprite_size_distribution: FStatelessRangeVec2 {
                min: [10.0, 10.0],
                max: [10.0, 10.0],
                is_uniform: true,
            },
            sprite_rotation_distribution: FStatelessRangeFloat { min: 0.0, max: 0.0 },
            mesh_scale_distribution: FStatelessRangeVec3 {
                min: [1.0, 1.0, 1.0],
                max: [1.0, 1.0, 1.0],
                is_uniform: true,
            },
            write_ribbon_width: false,
            ribbon_width_distribution: FStatelessRangeFloat {
                min: 10.0,
                max: 10.0,
            },
            initial_position_distribution: [0.0, 0.0, 0.0],
        }
    }
}

impl UNiagaraStatelessModuleInitializeParticle {
    /// Build immutable module data matching `BuildEmitterData`.
    pub fn build_emitter_data(&self) -> FInitParticleBuiltData {
        let mut module_flags = 0u32;
        if self.sprite_size_distribution.is_uniform {
            module_flags |= INIT_PARTICLE_FLAG_UNIFORM_SPRITE_SIZE;
        }
        if self.mesh_scale_distribution.is_uniform {
            module_flags |= INIT_PARTICLE_FLAG_UNIFORM_MESH_SCALE;
        }
        FInitParticleBuiltData {
            module_flags,
            lifetime_range: self.lifetime_distribution,
            initial_position: self.initial_position_distribution,
            initial_color: self.color_distribution,
            mass_range: self.mass_distribution,
            sprite_size_range: self.sprite_size_distribution,
            sprite_rotation_range: self.sprite_rotation_distribution,
            mesh_scale_range: self.mesh_scale_distribution,
            ribbon_width_range: self.ribbon_width_distribution,
        }
    }

    /// Compute GPU shader parameters with optional system transform scaling matching `SetShaderParameters`.
    pub fn set_shader_parameters(
        built: &FInitParticleBuiltData,
        transform_scale: [f32; 3],
        system_scale: Option<&FNiagaraStatelessSystemScaleBuildData>,
    ) -> FInitializeParticleShaderParameters {
        let (mut sprite_size_scale, mut sprite_size_bias) = built.sprite_size_range.to_scale_bias();
        let (sprite_rotation_scale, sprite_rotation_bias) =
            built.sprite_rotation_range.to_scale_bias();
        let (mesh_scale_scale, mesh_scale_bias) = built.mesh_scale_range.to_scale_bias();
        let (mut ribbon_width_scale, mut ribbon_width_bias) =
            built.ribbon_width_range.to_scale_bias();

        if let Some(sys_scale) = system_scale {
            if sys_scale.scale_initial_sprite_size {
                let raw = if sys_scale.scale_initial_sprite_size_by_single_axis {
                    transform_scale[sys_scale.scale_initial_sprite_size_axis.min(2)]
                } else {
                    transform_scale[0]
                        .max(transform_scale[1])
                        .max(transform_scale[2])
                };
                let scale = 1.0 + (raw - 1.0) * sys_scale.scale_initial_sprite_size_scale_amount;
                sprite_size_scale[0] *= scale;
                sprite_size_scale[1] *= scale;
                sprite_size_bias[0] *= scale;
                sprite_size_bias[1] *= scale;
            }
            if sys_scale.scale_initial_ribbon_width {
                let raw = if sys_scale.scale_initial_ribbon_width_by_single_axis {
                    transform_scale[sys_scale.scale_initial_ribbon_width_scaling_axis.min(2)]
                } else {
                    transform_scale[0]
                        .max(transform_scale[1])
                        .max(transform_scale[2])
                };
                let scale = 1.0 + (raw - 1.0) * sys_scale.scale_initial_ribbon_width_scale_amount;
                ribbon_width_scale *= scale;
                ribbon_width_bias *= scale;
            }
        }

        FInitializeParticleShaderParameters {
            module_flags: built.module_flags,
            initial_position: built.initial_position,
            initial_color: built.initial_color,
            sprite_size_scale,
            sprite_size_bias,
            sprite_rotation_scale,
            sprite_rotation_bias,
            mesh_scale_scale,
            mesh_scale_bias,
            ribbon_width_scale,
            ribbon_width_bias,
        }
    }

    /// Initialize particle current and previous attributes matching `NSMInitializeParticlePrivate::ParticleSimulate`.
    pub fn particle_simulate(
        params: &FInitializeParticleShaderParameters,
        particles: &mut [FStatelessInitParticleState],
    ) {
        let uniform_sprite = (params.module_flags & INIT_PARTICLE_FLAG_UNIFORM_SPRITE_SIZE) != 0;
        let uniform_mesh = (params.module_flags & INIT_PARTICLE_FLAG_UNIFORM_MESH_SCALE) != 0;

        for (i, p) in particles.iter_mut().enumerate() {
            let idx = i as u32;
            let ribbon_width = deterministic_rand(idx, 2, 0) * params.ribbon_width_scale
                + params.ribbon_width_bias;
            let r_s0 = deterministic_rand(idx, 3, 0);
            let r_s1 = if uniform_sprite {
                r_s0
            } else {
                deterministic_rand(idx, 3, 1)
            };
            let sprite_size = [
                r_s0 * params.sprite_size_scale[0] + params.sprite_size_bias[0],
                r_s1 * params.sprite_size_scale[1] + params.sprite_size_bias[1],
            ];
            let sprite_rot = deterministic_rand(idx, 4, 0) * params.sprite_rotation_scale
                + params.sprite_rotation_bias;
            let r_m0 = deterministic_rand(idx, 5, 0);
            let r_m1 = if uniform_mesh {
                r_m0
            } else {
                deterministic_rand(idx, 5, 1)
            };
            let r_m2 = if uniform_mesh {
                r_m0
            } else {
                deterministic_rand(idx, 5, 2)
            };
            let scale = [
                r_m0 * params.mesh_scale_scale[0] + params.mesh_scale_bias[0],
                r_m1 * params.mesh_scale_scale[1] + params.mesh_scale_bias[1],
                r_m2 * params.mesh_scale_scale[2] + params.mesh_scale_bias[2],
            ];

            p.position = params.initial_position;
            p.color = params.initial_color;
            p.ribbon_width = ribbon_width;
            p.sprite_size = sprite_size;
            p.sprite_rotation = sprite_rot;
            p.scale = scale;

            p.previous_position = params.initial_position;
            p.previous_ribbon_width = ribbon_width;
            p.previous_sprite_size = sprite_size;
            p.previous_sprite_rotation = sprite_rot;
            p.previous_scale = scale;
        }
    }

    /// Return written particle variables matching `GetOutputVariables`.
    pub fn get_output_variables(&self, filter: EStatelessVariableFilter) -> Vec<&'static str> {
        let mut vars = vec![
            "Particles.Position",
            "Particles.Color",
            "Particles.SpriteSize",
            "Particles.SpriteRotation",
            "Particles.Scale",
            "Particles.PreviousPosition",
            "Particles.PreviousSpriteSize",
            "Particles.PreviousSpriteRotation",
            "Particles.PreviousScale",
        ];
        if self.write_ribbon_width || filter == EStatelessVariableFilter::None {
            vars.push("Particles.RibbonWidth");
            vars.push("Particles.PreviousRibbonWidth");
        }
        vars
    }
}

/// Deterministic stateless PRNG in `[0, 1)` keyed by `(instance, stream, channel)`.
fn deterministic_rand(instance: u32, stream: u32, channel: u32) -> f32 {
    let mut x = instance
        .wrapping_mul(0x9e37_79b9)
        .wrapping_add(stream.wrapping_mul(0x85eb_ca6b))
        .wrapping_add(channel.wrapping_mul(0xc2b2_ae35));
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x >> 8) as f32 * (1.0 / 16_777_216.0)
}
