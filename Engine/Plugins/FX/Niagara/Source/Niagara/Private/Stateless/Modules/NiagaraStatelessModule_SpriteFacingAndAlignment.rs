use crate::compiled_data::FNiagaraVariableBase;

/// Stateless sprite facing & alignment module matching UE `UNiagaraStatelessModule_SpriteFacingAndAlignment`.
#[derive(Clone, Copy, Debug)]
pub struct UNiagaraStatelessModuleSpriteFacingAndAlignment {
    pub enabled: bool,
    pub sprite_facing_enabled: bool,
    pub sprite_alignment_enabled: bool,
    pub sprite_facing: [f32; 3],
    pub sprite_alignment: [f32; 3],
}

impl Default for UNiagaraStatelessModuleSpriteFacingAndAlignment {
    /// Construct a default sprite facing (+X) and alignment (+Y) module.
    fn default() -> Self {
        Self {
            enabled: true,
            sprite_facing_enabled: false,
            sprite_alignment_enabled: false,
            sprite_facing: [1.0, 0.0, 0.0],
            sprite_alignment: [0.0, 1.0, 0.0],
        }
    }
}

impl UNiagaraStatelessModuleSpriteFacingAndAlignment {
    /// Collect active (or all) sprite facing/alignment output variables matching `GetOutputVariables`.
    pub fn get_output_variables(&self, include_unused: bool) -> Vec<FNiagaraVariableBase> {
        let mut out = Vec::new();
        if self.sprite_facing_enabled || include_unused {
            out.push(FNiagaraVariableBase {
                name: "SpriteFacing".to_string(),
                type_name: "Vec3".to_string(),
                ..Default::default()
            });
            out.push(FNiagaraVariableBase {
                name: "Previous.SpriteFacing".to_string(),
                type_name: "Vec3".to_string(),
                ..Default::default()
            });
        }
        if self.sprite_alignment_enabled || include_unused {
            out.push(FNiagaraVariableBase {
                name: "SpriteAlignment".to_string(),
                type_name: "Vec3".to_string(),
                ..Default::default()
            });
            out.push(FNiagaraVariableBase {
                name: "Previous.SpriteAlignment".to_string(),
                type_name: "Vec3".to_string(),
                ..Default::default()
            });
        }
        out
    }

    /// Write facing and alignment vectors into current and previous buffers matching `ParticleSimulate`.
    pub fn simulate_particles(
        &self,
        facing: Option<&mut [[f32; 3]]>,
        previous_facing: Option<&mut [[f32; 3]]>,
        alignment: Option<&mut [[f32; 3]]>,
        previous_alignment: Option<&mut [[f32; 3]]>,
    ) {
        if !self.enabled {
            return;
        }
        if self.sprite_facing_enabled {
            if let Some(buf) = facing {
                buf.fill(self.sprite_facing);
            }
            if let Some(buf) = previous_facing {
                buf.fill(self.sprite_facing);
            }
        }
        if self.sprite_alignment_enabled {
            if let Some(buf) = alignment {
                buf.fill(self.sprite_alignment);
            }
            if let Some(buf) = previous_alignment {
                buf.fill(self.sprite_alignment);
            }
        }
    }
}
