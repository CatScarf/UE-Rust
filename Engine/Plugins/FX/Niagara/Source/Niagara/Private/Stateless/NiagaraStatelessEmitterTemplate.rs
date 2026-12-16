use crate::compiled_data::FNiagaraVariableBase;
use crate::niagara_stateless_common::{FNiagaraStatelessGlobals, STATELESS_FEATURE_EXECUTE_GPU};

/// Asset registry tag name matching `NiagaraStatelessEmitterTemplatePrivate::NAME_ExposedToLibrary`.
pub const NAME_EXPOSED_TO_LIBRARY: &str = "bExposedToLibrary";

/// Canonical 25 modules in `UNiagaraStatelessEmitterDefault::InitModulesAndAttributes`.
pub const DEFAULT_STATELESS_MODULES: [&str; 25] = [
    "NiagaraStatelessModule_InitializeParticle",
    "NiagaraStatelessModule_InitialMeshOrientation",
    "NiagaraStatelessModule_ShapeLocation",
    "NiagaraStatelessModule_AddVelocity",
    "NiagaraStatelessModule_AccelerationForce",
    "NiagaraStatelessModule_CurlNoiseForce",
    "NiagaraStatelessModule_Drag",
    "NiagaraStatelessModule_GravityForce",
    "NiagaraStatelessModule_ApplyOwnerScaleToAttributes",
    "NiagaraStatelessModule_SolveVelocitiesAndForces",
    "NiagaraStatelessModule_CameraOffset",
    "NiagaraStatelessModule_DecalAttributes",
    "NiagaraStatelessModule_DynamicMaterialParameters",
    "NiagaraStatelessModule_LightAttributes",
    "NiagaraStatelessModule_MeshIndex",
    "NiagaraStatelessModule_MeshRotationRate",
    "NiagaraStatelessModule_ScaleColor",
    "NiagaraStatelessModule_ScaleRibbonWidth",
    "NiagaraStatelessModule_ScaleSpriteSize",
    "NiagaraStatelessModule_ScaleSpriteSizeBySpeed",
    "NiagaraStatelessModule_ScaleMeshSize",
    "NiagaraStatelessModule_ScaleMeshSizeBySpeed",
    "NiagaraStatelessModule_SpriteFacingAndAlignment",
    "NiagaraStatelessModule_SpriteRotationRate",
    "NiagaraStatelessModule_SubUVAnimation",
];

/// Stateless module metadata descriptor used when building template variables and parameters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FStatelessTemplateModuleSpec {
    pub class_name: String,
    pub is_valid_stateless_module: bool,
    pub feature_mask: u32,
    pub output_variables: Vec<FNiagaraVariableBase>,
    pub shader_parameter_bytes: usize,
}

/// Shader parameter member offset matching `FShaderParametersMetadata::FMember`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FStatelessShaderParamMember {
    pub name: String,
    pub byte_offset: usize,
    pub byte_size: usize,
}

/// Stateless emitter template matching UE `UNiagaraStatelessEmitterTemplate`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraStatelessEmitterTemplate {
    pub name: String,
    pub exposed_to_library: bool,
    pub is_modifying_template: bool,
    pub modules: Vec<FStatelessTemplateModuleSpec>,
    pub implicit_variables: Vec<FNiagaraVariableBase>,
    pub module_variables: Vec<FNiagaraVariableBase>,
    pub shader_output_variables: Vec<FNiagaraVariableBase>,
    pub num_shader_output_variables: usize,
    pub shader_param_members: Vec<FStatelessShaderParamMember>,
    pub particle_output_components_byte_offset: Option<usize>,
}

impl UNiagaraStatelessEmitterTemplate {
    /// Filter invalid modules and rebuild variables and shader parameters (`InitModulesAndAttributes`).
    pub fn init_modules_and_attributes(&mut self, globals: &FNiagaraStatelessGlobals) {
        self.modules.retain(|m| m.is_valid_stateless_module);
        self.build_variables(globals);
        self.build_shader_parameters();
    }

    /// Build implicit, module, and GPU shader output variables matching `BuildVariables`.
    pub fn build_variables(&mut self, globals: &FNiagaraStatelessGlobals) {
        self.implicit_variables.clear();
        self.module_variables.clear();
        self.shader_output_variables.clear();

        if let Some(uid) = globals
            .current_variables
            .iter()
            .find(|v| v.name == "UniqueID")
        {
            self.implicit_variables.push(uid.clone());
        }
        if let Some(mrand) = globals
            .current_variables
            .iter()
            .find(|v| v.name == "MaterialRandom")
        {
            self.implicit_variables.push(mrand.clone());
        }
        self.shader_output_variables = self.implicit_variables.clone();

        for module in &self.modules {
            let shader_output = (module.feature_mask & STATELESS_FEATURE_EXECUTE_GPU) != 0;
            for var in &module.output_variables {
                if !self.module_variables.contains(var) {
                    self.module_variables.push(var.clone());
                }
                if shader_output && !self.shader_output_variables.contains(var) {
                    self.shader_output_variables.push(var.clone());
                }
            }
        }
        self.num_shader_output_variables = self.shader_output_variables.len();
    }

    /// Assemble shader parameter metadata and record `ParticleOutputComponents` offset (`BuildShaderParameters`).
    pub fn build_shader_parameters(&mut self) {
        self.shader_param_members.clear();
        let mut cursor = 0usize;
        // CommonShaderParameters nested struct aligned to 16 bytes.
        let common_size = 64usize;
        self.shader_param_members.push(FStatelessShaderParamMember {
            name: "CommonParameters".to_string(),
            byte_offset: cursor,
            byte_size: common_size,
        });
        cursor += common_size;

        for module in &self.modules {
            if module.shader_parameter_bytes > 0 {
                let aligned = cursor.div_ceil(16) * 16;
                self.shader_param_members.push(FStatelessShaderParamMember {
                    name: module.class_name.clone(),
                    byte_offset: aligned,
                    byte_size: module.shader_parameter_bytes,
                });
                cursor = aligned + module.shader_parameter_bytes;
            }
        }

        let output_offset = cursor.div_ceil(16) * 16;
        let output_bytes = self.num_shader_output_variables * 4;
        self.shader_param_members.push(FStatelessShaderParamMember {
            name: "ParticleOutputComponents".to_string(),
            byte_offset: output_offset,
            byte_size: output_bytes,
        });
        self.particle_output_components_byte_offset = Some(output_offset);
    }

    /// Write output component offsets into `shader_parameters_base` matching `SetShaderParameters`.
    pub fn set_shader_parameters(
        &self,
        shader_parameters_base: &mut [u8],
        shader_output_variable_offsets: &[i32],
    ) -> Result<usize, String> {
        let Some(byte_offset) = self.particle_output_components_byte_offset else {
            return Ok(0);
        };
        let count = shader_output_variable_offsets
            .len()
            .min(self.num_shader_output_variables);
        let needed = byte_offset + count * 4;
        if shader_parameters_base.len() < needed {
            return Err(format!(
                "Shader parameter buffer too small ({} < {needed})",
                shader_parameters_base.len()
            ));
        }
        for (i, &val) in shader_output_variable_offsets
            .iter()
            .take(count)
            .enumerate()
        {
            let start = byte_offset + i * 4;
            shader_parameters_base[start..start + 4].copy_from_slice(&val.to_le_bytes());
        }
        Ok(count)
    }

    /// Return the asset registry tag pair matching `GetAssetRegistryTags`.
    pub fn get_asset_registry_tag(&self) -> (&'static str, &'static str) {
        (
            NAME_EXPOSED_TO_LIBRARY,
            if self.exposed_to_library {
                "true"
            } else {
                "false"
            },
        )
    }

    /// Parse `bExposedToLibrary` from asset registry tags matching `IsExposedToLibrary`.
    pub fn is_exposed_to_library(tags: &[(&str, &str)]) -> bool {
        tags.iter()
            .find(|(k, _)| *k == NAME_EXPOSED_TO_LIBRARY)
            .is_some_and(|(_, v)| v.eq_ignore_ascii_case("true"))
    }
}

/// Construct the canonical `UNiagaraStatelessEmitterDefault` template with all 25 UE 6 modules.
pub fn build_default_stateless_emitter_template(
    globals: &FNiagaraStatelessGlobals,
) -> UNiagaraStatelessEmitterTemplate {
    let mut tpl = UNiagaraStatelessEmitterTemplate {
        name: "NiagaraStatelessEmitterDefault".to_string(),
        exposed_to_library: true,
        modules: DEFAULT_STATELESS_MODULES
            .iter()
            .map(|&name| FStatelessTemplateModuleSpec {
                class_name: name.to_string(),
                is_valid_stateless_module: true,
                feature_mask: STATELESS_FEATURE_EXECUTE_GPU,
                output_variables: Vec::new(),
                shader_parameter_bytes: 16,
            })
            .collect(),
        ..Default::default()
    };
    tpl.init_modules_and_attributes(globals);
    tpl
}
